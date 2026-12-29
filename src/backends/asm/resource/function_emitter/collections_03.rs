impl<'a> FunctionEmitter<'a> {
    fn emit_list_mutate(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListOperation,
        arguments: &[ValueId],
        inserted_id: Option<crate::resource_ir::DynamicElementId>,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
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
                format!("ListMutate ValueId {} no referencia una llamada", call.0),
            ));
        };
        let list_type = self.expression(container)?.ty.clone();
        let element_type = list_element_type(&list_type)
            .ok_or_else(|| fail(self.function, "ListMutate no contiene una List tipada"))?;
        let runtime = list_runtime_name(&list_type)
            .ok_or_else(|| fail(self.function, "ListMutate sin runtime de List verificado"))?;
        if receiver != container
            || call_arguments != arguments
            || !is_supported_list_type(&list_type)
        {
            return Err(fail(
                self.function,
                "ListMutate no coincide con su receptor, tipo o argumentos",
            ));
        }
        match operation {
            crate::resource_ir::ListOperation::Pop
                if name == "pop"
                    && is_list_i64(&list_type)
                    && arguments.is_empty()
                    && option_payload_type(&expression.ty) == Some(&Type::I64)
                    && argument_modes.is_empty()
                    && inserted_id.is_none() =>
            {
                self.line(format!(
                    "leaq {}(%rbp), %rdi",
                    self.list_storage(container)?
                ));
                self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(call)?));
                self.line("call lg_list_i64_pop");
            }
            crate::resource_ir::ListOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && argument_modes.is_empty()
                    && inserted_id.is_none() =>
            {
                self.line(format!(
                    "leaq {}(%rbp), %rdi",
                    self.list_storage(container)?
                ));
                self.line(format!("call {runtime}_clear"));
            }
            crate::resource_ir::ListOperation::Push
                if name == "push"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *element_type
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own]
                    && inserted_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::ListValue
                    }) =>
            {
                self.emit_list_insert(
                    container,
                    arguments[0],
                    inserted_id.unwrap(),
                    pending_moves,
                )?;
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("ListMutate {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

}
