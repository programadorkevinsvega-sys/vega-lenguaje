impl<'a> FunctionEmitter<'a> {
    fn emit_map_insert(
        &mut self,
        container: ValueId,
        key: ValueId,
        value: ValueId,
        key_id: crate::resource_ir::DynamicElementId,
        value_id: crate::resource_ir::DynamicElementId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let map_type = self.expression(container)?.ty.clone();
        let (key_type, value_type) = map_types(&map_type)
            .ok_or_else(|| fail(self.function, "MapInsert no contiene un Map tipado"))?;
        if !is_supported_map_type(&map_type)
            || self.expression(key)?.ty != *key_type
            || self.expression(value)?.ty != *value_type
            || key_id.container != container
            || key_id.role != crate::resource_ir::ElementRole::MapKey
            || value_id.container != container
            || value_id.role != crate::resource_ir::ElementRole::MapValue
            || key_id == value_id
        {
            return Err(fail(
                self.function,
                "MapInsert no conserva tipos o identidades independientes",
            ));
        }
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
        let map = self.map_storage(container)?;
        let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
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
        Ok(())
    }

    fn emit_map_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapReadOperation,
        arguments: &[ValueId],
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = expression.kind
        else {
            return Err(fail(
                self.function,
                format!("MapRead ValueId {} no referencia una llamada", call.0),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let (key_type, value_type) = map_types(&map_type)
            .ok_or_else(|| fail(self.function, "MapRead no contiene un Map tipado"))?;
        if receiver != container || call_arguments != arguments || !is_supported_map_type(&map_type)
        {
            return Err(fail(
                self.function,
                "MapRead no coincide con su receptor, tipo o argumentos",
            ));
        }
        let map = self.map_storage(container)?;
        let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
        match operation {
            crate::resource_ir::MapReadOperation::Get
                if name == "get"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *key_type
                    && option_payload_type(&expression.ty) == Some(value_type) =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                let owner = value_type
                    .is_resource()
                    .then(|| self.owner_for(call))
                    .transpose()?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                } else if let Some(owner) = owner {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                    self.line(format!("movq ${}, %rcx", owner.function));
                    self.line(format!("movq ${}, %r8", owner.index));
                    self.line(format!("movq ${}, %r9", owner_kind(owner.kind)));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                }
                self.line(format!("call {runtime}_get"));
            }
            crate::resource_ir::MapReadOperation::ContainsKey
                if name == "contains_key"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *key_type
                    && expression.ty == Type::Bool =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                }
                self.line(format!("call {runtime}_contains"));
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::Len
                if name == "len" && arguments.is_empty() && expression.ty == Type::I64 =>
            {
                self.line(format!("movq {}, %rax", field(map, MAP_I64_LEN)));
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::IsEmpty
                if name == "is_empty" && arguments.is_empty() && expression.ty == Type::Bool =>
            {
                self.line(format!("cmpq $0, {}", field(map, MAP_I64_LEN)));
                self.line("sete %al");
                self.line("movzbq %al, %rax");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::Keys
                if name == "keys"
                    && arguments.is_empty()
                    && is_supported_list_type(&expression.ty)
                    && list_element_type(&expression.ty) == Some(key_type) =>
            {
                let owner = self.owner_for(call)?;
                let result = self.list_storage(call)?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("leaq {}(%rbp), %rsi", result));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                if is_map_i64_i64(&map_type) {
                    self.line("movq $0, %r9");
                    self.line("call lg_map_i64_project");
                } else {
                    self.line(format!("call {runtime}_keys"));
                }
            }
            crate::resource_ir::MapReadOperation::Values
                if name == "values"
                    && arguments.is_empty()
                    && is_supported_list_type(&expression.ty)
                    && list_element_type(&expression.ty) == Some(value_type) =>
            {
                let owner = self.owner_for(call)?;
                let result = self.list_storage(call)?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("leaq {}(%rbp), %rsi", result));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                if is_map_i64_i64(&map_type) {
                    self.line("movq $1, %r9");
                    self.line("call lg_map_i64_project");
                } else {
                    self.line(format!("call {runtime}_values"));
                }
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("MapRead {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

}
