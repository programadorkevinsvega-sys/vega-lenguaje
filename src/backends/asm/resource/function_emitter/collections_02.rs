impl<'a> FunctionEmitter<'a> {
    fn emit_map_mutate(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapOperation,
        arguments: &[ValueId],
        inserted_ids: (
            Option<crate::resource_ir::DynamicElementId>,
            Option<crate::resource_ir::DynamicElementId>,
        ),
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let (inserted_key_id, inserted_value_id) = inserted_ids;
        let expression = self.expression(call)?.clone();
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            argument_modes,
            ..
        } = expression.kind
        else {
            return Err(fail(
                self.function,
                format!("MapMutate ValueId {} no referencia una llamada", call.0),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let (key_type, value_type) = map_types(&map_type)
            .ok_or_else(|| fail(self.function, "MapMutate no contiene un Map tipado"))?;
        if receiver != container || call_arguments != arguments || !is_supported_map_type(&map_type)
        {
            return Err(fail(
                self.function,
                "MapMutate no coincide con su receptor, tipo o argumentos",
            ));
        }
        let map = self.map_storage(container)?;
        let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
        match operation {
            crate::resource_ir::MapOperation::Insert
                if name == "insert"
                    && arguments.len() == 2
                    && self.expression(arguments[0])?.ty == *key_type
                    && self.expression(arguments[1])?.ty == *value_type
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own, ParamMode::Own]
                    && inserted_key_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapKey
                    })
                    && inserted_value_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapValue
                    })
                    && inserted_key_id != inserted_value_id =>
            {
                let key = arguments[0];
                let value = arguments[1];
                if key_type.is_resource() {
                    self.emit_owned_expression(key, pending_moves)?;
                } else {
                    self.emit_expression(key, pending_moves)?;
                }
                if value_type.is_resource() {
                    self.emit_owned_expression(value, pending_moves)?;
                } else {
                    self.emit_expression(value, pending_moves)?;
                }
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                    self.line(format!(
                        "movq {}, %rdx",
                        field(self.value_storage(value)?, 0)
                    ));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(value)?));
                }
                self.line(format!("call {runtime}_set"));
            }
            crate::resource_ir::MapOperation::Remove
                if name == "remove"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *key_type
                    && option_payload_type(&expression.ty) == Some(value_type)
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                }
                self.line(format!("call {runtime}_remove"));
            }
            crate::resource_ir::MapOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("call {runtime}_clear"));
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("MapMutate {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_list_insert(
        &mut self,
        container: ValueId,
        element: ValueId,
        id: crate::resource_ir::DynamicElementId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let list_type = self.expression(container)?.ty.clone();
        let element_type = list_element_type(&list_type)
            .ok_or_else(|| fail(self.function, "ListInsert no contiene una List tipada"))?;
        if !is_supported_list_type(&list_type)
            || self.expression(element)?.ty != *element_type
            || id.container != container
            || id.role != crate::resource_ir::ElementRole::ListValue
        {
            return Err(fail(
                self.function,
                "ListInsert no conserva tipo o identidad de elemento",
            ));
        }
        if is_owner_type(element_type) {
            self.emit_owned_expression(element, pending_moves)?;
        } else {
            self.emit_expression(element, pending_moves)?;
        }
        let list = self.list_storage(container)?;
        let runtime = list_runtime_name(&list_type).expect("supported List runtime");
        self.line(format!("leaq {}(%rbp), %rdi", list));
        self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(element)?));
        self.line(format!("call {runtime}_push"));
        Ok(())
    }

    fn emit_list_clone(
        &mut self,
        call: ValueId,
        source: ValueId,
        owner_slot: Option<LocalId>,
    ) -> Result<(), String> {
        let list_type = self.expression(call)?.ty.clone();
        let call_is_verified_clone = matches!(
            &self.expression(call)?.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                arguments,
                receiver_mode: Some(ParamMode::Read),
                ..
            } if *receiver == source && name == "clone" && arguments.is_empty()
        );
        if !is_supported_list_type(&list_type)
            || self.expression(source)?.ty != list_type
            || !call_is_verified_clone
        {
            return Err(fail(
                self.function,
                "ListClone requiere una llamada clone read de la misma especialización List",
            ));
        }
        let runtime = list_runtime_name(&list_type).expect("supported List runtime");
        let destination = owner_slot
            .map(|local| self.frame.local(local))
            .transpose()?
            .unwrap_or(self.value_storage(call)?);
        let owner = self.owner_for(call)?;
        self.line(format!("leaq {}(%rbp), %rdi", self.list_storage(source)?));
        self.line(format!("leaq {}(%rbp), %rsi", destination));
        self.line(format!("movq ${}, %rdx", owner.function));
        self.line(format!("movq ${}, %rcx", owner.index));
        self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
        self.line(format!("call {runtime}_clone"));
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_list_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListReadOperation,
        arguments: &[ValueId],
        signature: &crate::resource_ir::ListReadSignature,
    ) -> Result<(), String> {
        if !is_list_i64(&signature.container_type)
            || signature.argument_types.len() != arguments.len()
        {
            return Err(fail(
                self.function,
                "ListRead no conserva el tipo de receptor o la aridad de argumentos",
            ));
        }
        let list = self.list_storage(container)?;
        let destination = self.value_storage(call)?;
        match operation {
            crate::resource_ir::ListReadOperation::Get
                if arguments.len() == 1
                    && signature.argument_types.len() == 1
                    && signature.argument_types[0] == Type::I64
                    && option_payload_type(&signature.result_type) == Some(&Type::I64) =>
            {
                let index = arguments[0];
                let none = self.fresh_label("list_get_none");
                let done = self.fresh_label("list_get_done");
                self.emit_expression(index, &mut BTreeSet::new())?;
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(index)?, 0)
                ));
                self.line("testq %rax, %rax");
                self.line(format!("js {none}"));
                self.line(format!("cmpq {}, %rax", field(list, LIST_I64_LEN)));
                self.line(format!("jae {none}"));
                self.line(format!("leaq {}(%rbp), %rdi", list));
                self.line(format!(
                    "movq {}, %rsi",
                    field(self.value_storage(index)?, 0)
                ));
                self.line("call lg_list_i64_at");
                self.line(format!("movq %rax, {}", field(destination, 1)));
                self.line(format!("movq $1, {}", field(destination, 0)));
                self.line(format!("jmp {done}"));
                self.label(none);
                self.line(format!("movq $0, {}", field(destination, 1)));
                self.line(format!("movq $0, {}", field(destination, 0)));
                self.label(done);
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("ListRead {operation:?} no soportado o incoherente"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

}
