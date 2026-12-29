impl<'a> FunctionEmitter<'a> {
    fn emit_struct_constructor(
        &mut self,
        value: ValueId,
        ty: &Type,
        arguments: &[ValueId],
        owner_slot: Option<LocalId>,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let layout = layout_type(ty).ok_or_else(|| fail(self.function, "Struct sin layout"))?;
        let fields = struct_fields_for_type(ty, self.drop_plans).ok_or_else(|| {
            fail(
                self.function,
                format!("Struct sin Drop/layout verificado: {ty:?}"),
            )
        })?;
        if fields.len() != arguments.len() {
            return Err(fail(
                self.function,
                "aridad ConstructStruct no coincide con layout",
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(value, slot);
        }
        let destination = self.value_storage(value)?;
        let owner = self.owner_for(value)?;
        for index in 0..STRUCT_HEADER_WORDS {
            self.line(format!("movq $0, {}", field(destination, index)));
        }
        self.line(format!(
            "movq ${}, {}",
            owner.function,
            field(destination, 0)
        ));
        self.line(format!("movq ${}, {}", owner.index, field(destination, 1)));
        self.line(format!(
            "movq ${}, {}",
            owner_kind(owner.kind),
            field(destination, 2)
        ));
        self.line(format!("movq $1, {}", field(destination, 3)));

        let mut offset = STRUCT_HEADER_WORDS;
        for (field_layout, argument) in fields.iter().zip(arguments) {
            let actual = self.expression(*argument)?.ty.clone();
            let field_base = destination + (offset as isize) * 8;
            let expected_layout = layout_type(&actual)
                .ok_or_else(|| fail(self.function, "tipo de campo sin representación ASM"))?;
            if expected_layout != field_layout.ty {
                return Err(fail(
                    self.function,
                    format!(
                        "ConstructStruct field '{}' no coincide con tipo concreto",
                        field_layout.name
                    ),
                ));
            }
            if actual == Type::String {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.move_record(self.value_storage(*argument)?, field_base);
            } else if is_supported_list_type(&actual) {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.move_list_record(self.value_storage(*argument)?, field_base);
            } else if is_supported_map_type(&actual) {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.move_map_record(self.value_storage(*argument)?, field_base);
            } else if is_supported_struct_type(&actual, self.drop_plans) {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.emit_move_aggregate(self.value_storage(*argument)?, field_base, &actual)?;
            } else if matches!(actual, Type::I64 | Type::Bool) {
                self.emit_expression(*argument, pending_moves)?;
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(*argument)?, 0)
                ));
                self.line(format!("movq %rax, {}", field(field_base, 0)));
            } else {
                return Err(fail(
                    self.function,
                    format!("campo Struct ASM no soportado: {actual:?}"),
                ));
            }
            offset += layout_words(&field_layout.ty, self.drop_plans)
                .ok_or_else(|| fail(self.function, "tamaño de campo Struct no verificado"))?;
        }
        let _ = layout;
        self.emitted.insert(value);
        Ok(())
    }

    fn emit_construct_result(
        &mut self,
        value: ValueId,
        variant: &str,
        payload: ValueId,
        owner_slot: Option<LocalId>,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let result_ty = self.expression(value)?.ty.clone();
        let (ok_ty, err_ty) = result_types(&result_ty)
            .filter(|_| is_supported_result_type(&result_ty, self.drop_plans))
            .ok_or_else(|| {
                fail(
                    self.function,
                    format!("ConstructResult no soportado: {result_ty:?}"),
                )
            })?;
        let payload_ty = match variant {
            "Ok" => ok_ty,
            "Err" => err_ty,
            _ => {
                return Err(fail(
                    self.function,
                    format!("variante Result desconocida: {variant}"),
                ))
            }
        };
        if self.expression(payload)?.ty != *payload_ty {
            return Err(fail(
                self.function,
                "payload ConstructResult no coincide con tipo verificado",
            ));
        }
        if payload_ty.is_resource() {
            self.emit_owned_expression(payload, pending_moves)?;
        } else if *payload_ty != Type::Unit {
            self.emit_expression(payload, pending_moves)?;
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(value, slot);
        }
        let destination = self.value_storage(value)?;
        for index in 0..frame_width(&result_ty, None, self.drop_plans) {
            self.line(format!("movq $0, {}", field(destination, index)));
        }
        self.line(format!(
            "movq ${}, {}",
            i32::from(variant == "Ok"),
            field(destination, 0)
        ));
        if *payload_ty != Type::Unit {
            let source = self.value_storage(payload)?;
            let width = result_payload_words(payload_ty, self.drop_plans)
                .ok_or_else(|| fail(self.function, "payload Result sin layout"))?;
            for index in 0..width {
                self.line(format!("movq {}, %rax", field(source, index)));
                self.line(format!("movq %rax, {}", field(destination + 8, index)));
                if payload_ty.is_resource() {
                    self.line(format!("movq $0, {}", field(source, index)));
                }
            }
        }
        self.emitted.insert(value);
        Ok(())
    }

    fn move_map_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn copy_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", MAP_I64_ACTIVE * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
    }

    fn move_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.copy_map_from_pointer(source_register, destination);
        self.line(format!("movq {}, %r10", source_register));
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_map_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn move_list_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn copy_list_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", LIST_I64_ACTIVE * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
    }

    fn move_list_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.copy_list_from_pointer(source_register, destination);
        self.line(format!("movq {}, %r10", source_register));
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_list_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

}
