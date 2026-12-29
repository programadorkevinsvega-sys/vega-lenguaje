impl<'a> FunctionEmitter<'a> {
    fn move_from_pointer(&mut self, source_register: &str, destination: isize, check: bool) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        if check {
            self.line(format!("cmpq $1, {}(%r10)", STRING_ACTIVE * 8));
            self.line("jne .Lvega_string_invalid_owner");
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn move_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn emit_drop(&mut self, base: isize, block: u32, instruction: usize, conditional: bool) {
        let _ = (block, instruction);
        let done = self.fresh_label("drop_done");
        let active = self.fresh_label("drop_active");
        let skip_free = self.fresh_label("drop_clear");
        self.line(format!("cmpq $1, {}", field(base, STRING_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("cmpq $0, {}", field(base, STRING_HEAP)));
        self.line(format!("je {skip_free}"));
        self.line(format!("cmpq $1, {}", field(base, STRING_HEAP)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %rdi", field(base, STRING_PTR)));
        self.line("testq %rdi, %rdi");
        self.line("je .Lvega_string_invalid_owner");
        self.line("call free@PLT");
        self.label(skip_free);
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
    }

    fn emit_move_aggregate(
        &mut self,
        source: isize,
        destination: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        if source == destination {
            return Ok(());
        }
        if width < STRUCT_HEADER_WORDS {
            return Err(fail(self.function, "Struct ASM sin header de ownership"));
        }
        self.line(format!("cmpq $1, {}", field(source, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}", field(source, index)));
        }
        Ok(())
    }

    fn move_aggregate_from_pointer(
        &mut self,
        source_register: &str,
        destination: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", 3 * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
        Ok(())
    }

    fn move_aggregate_to_pointer(
        &mut self,
        source: isize,
        pointer_slot: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}", field(source, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}", field(source, index)));
        }
        Ok(())
    }

    fn move_result_to_pointer(
        &mut self,
        source: isize,
        pointer_slot: isize,
        ty: &Type,
    ) -> Result<(), String> {
        if !is_supported_result_type(ty, self.drop_plans) {
            return Err(fail(
                self.function,
                "retorno Result carece de layout/Drop verificado",
            ));
        }
        let width = frame_width(ty, None, self.drop_plans);
        let valid = self.fresh_label("result_return_valid");
        self.line(format!("cmpq $0, {}", field(source, 0)));
        self.line(format!("je {valid}"));
        self.line(format!("cmpq $1, {}", field(source, 0)));
        self.line("jne .Lvega_string_invalid_owner");
        self.label(valid);
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
            self.line(format!("movq $0, {}", field(source, index)));
        }
        self.line(format!("movq $2, {}", field(source, 0)));
        Ok(())
    }

    fn emit_struct_drop_layout(
        &mut self,
        base: isize,
        layout: &LayoutType,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let crate::drop_glue::DropGlueBody::Struct { fields } =
            drop_body_for_layout(layout, self.drop_plans).ok_or_else(|| {
                fail(
                    self.function,
                    format!("Drop glue Struct no encontrado: {layout:?}"),
                )
            })?
        else {
            return Err(fail(
                self.function,
                format!("Drop glue no es Struct: {layout:?}"),
            ));
        };
        let done = self.fresh_label("struct_drop_done");
        let active = self.fresh_label("struct_drop_active");
        self.line(format!("cmpq $1, {}", field(base, 3)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        let mut offset = STRUCT_HEADER_WORDS;
        for (field_index, field_layout) in fields.iter().enumerate() {
            let field_base = base + (offset as isize) * 8;
            match &field_layout.ty {
                LayoutType::String => {
                    self.emit_drop(field_base, block, instruction + field_index + 1, true);
                }
                LayoutType::Named { .. }
                    if matches!(
                        drop_body_for_layout(&field_layout.ty, self.drop_plans),
                        Some(crate::drop_glue::DropGlueBody::Struct { .. })
                    ) =>
                {
                    self.emit_struct_drop_layout(
                        field_base,
                        &field_layout.ty,
                        block,
                        instruction + field_index + 1,
                        true,
                    )?;
                }
                LayoutType::Named { name, args } if name == "List" && args.len() == 1 => {
                    let field_ty = type_from_layout(&field_layout.ty)
                        .ok_or_else(|| fail(self.function, "campo List sin tipo ASM"))?;
                    let runtime = list_runtime_name(&field_ty)
                        .ok_or_else(|| fail(self.function, "List de campo sin runtime ASM"))?;
                    self.line(format!("leaq {}(%rbp), %rdi", field_base));
                    self.line(format!("call {runtime}_drop"));
                }
                LayoutType::Named { name, args } if name == "Map" && args.len() == 2 => {
                    let field_ty = type_from_layout(&field_layout.ty)
                        .ok_or_else(|| fail(self.function, "campo Map sin tipo ASM"))?;
                    let runtime = map_runtime_name(&field_ty)
                        .ok_or_else(|| fail(self.function, "Map de campo sin runtime ASM"))?;
                    self.line(format!("leaq {}(%rbp), %rdi", field_base));
                    self.line(format!("call {runtime}_drop"));
                }
                LayoutType::I64 | LayoutType::Bool => {}
                other => {
                    return Err(fail(
                        self.function,
                        format!("Drop de campo Struct ASM no soportado: {other:?}"),
                    ));
                }
            }
            offset =
                offset
                    .checked_add(layout_words(&field_layout.ty, self.drop_plans).ok_or_else(
                        || fail(self.function, "tamaño de campo Struct no verificado"),
                    )?)
                    .ok_or_else(|| fail(self.function, "overflow en layout Struct"))?;
        }
        let width = layout_words(layout, self.drop_plans)
            .ok_or_else(|| fail(self.function, "tamaño de Struct no verificado"))?;
        for index in 0..width {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
        Ok(())
    }

}
