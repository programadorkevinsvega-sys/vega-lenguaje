use super::imports::{
    fail, field, is_cloneable_map_type, is_map_i64_i64, is_supported_map_type, map_runtime_name,
    map_types, option_payload_type, owner_kind, BTreeSet, FunctionEmitter, LocalId, ParamMode,
    Type, ValueId,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_map_clone(
        &mut self,
        call: ValueId,
        source: ValueId,
        owner_slot: Option<LocalId>,
    ) -> Result<(), String> {
        let map_type = self.expression(call)?.ty.clone();
        let call_is_verified_clone = matches!(
            &self.expression(call)?.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                arguments,
                receiver_mode: Some(ParamMode::Read),
                ..
            } if *receiver == source && name == "clone" && arguments.is_empty()
        );
        if self.expression(source)?.ty != map_type
            || !is_cloneable_map_type(&map_type)
            || !call_is_verified_clone
        {
            return Err(fail(
                self.function,
                format!("MapClone requiere clonación profunda verificada; especialización no soportada: {map_type:?}"),
            ));
        }
        let runtime = map_runtime_name(&map_type).expect("cloneable Map has a runtime");
        let destination = owner_slot
            .map(|local| self.frame.local(local))
            .transpose()?
            .unwrap_or(self.value_storage(call)?);
        let owner = self.owner_for(call)?;
        self.line(format!("leaq {}(%rbp), %rdi", self.map_storage(source)?));
        self.line(format!("leaq {}(%rbp), %rsi", destination));
        self.line(format!("movq ${}, %rdx", owner.function));
        self.line(format!("movq ${}, %rcx", owner.index));
        self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
        self.line(format!("call {runtime}_clone"));
        self.emitted.insert(call);
        Ok(())
    }

    pub(super) fn emit_map_mutate(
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

    pub(super) fn emit_map_insert(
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
}
