use super::imports::{
    fail, field, is_supported_list_type, is_supported_option_type, is_supported_result_type,
    option_payload_type, record_words, result_payload_words, result_types, BTreeSet,
    FunctionEmitter, LocalId, ParamMode, Type, ValueId, LIST_I64_ACTIVE, LIST_I64_CAP,
    LIST_I64_LEN,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_unwrap_or_named_call(
        &mut self,
        call: ValueId,
        expression: &crate::resource_ir::ResourceValue,
        callee: crate::resource_ir::ResourceCallable,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<Option<String>, String> {
        let name = match callee {
            crate::resource_ir::ResourceCallable::Method { receiver, name }
                if name == "unwrap"
                    && result_types(&self.expression(receiver)?.ty)
                        .is_some_and(|(ok, _)| ok == &expression.ty)
                    && is_supported_result_type(
                        &self.expression(receiver)?.ty,
                        self.drop_plans,
                    )
                    && arguments.is_empty() =>
            {
                self.emit_owned_expression(receiver, pending_moves)?;
                let source = self.value_storage(receiver)?;
                let destination = self.value_storage(call)?;
                self.line(format!("cmpq $1, {}", field(source, 0)));
                self.line("jne .Lvega_option_unwrap_failure");
                let width = result_payload_words(&expression.ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Ok sin layout"))?;
                for index in 0..width {
                    self.line(format!("movq {}, %rax", field(source + 8, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source + 8, index)));
                }
                self.line(format!("movq $2, {}", field(source, 0)));
                self.emitted.insert(receiver);
                return Ok(None);
            }
            crate::resource_ir::ResourceCallable::Method { receiver, name }
                if name == "unwrap"
                    && arguments.is_empty()
                    && option_payload_type(&self.expression(receiver)?.ty)
                        == Some(&expression.ty)
                    && is_supported_option_type(&self.expression(receiver)?.ty) =>
            {
                if let crate::resource_ir::ResourceValueOperation::Local(local) =
                    &self.expression(receiver)?.kind
                {
                    let local = *local;
                    if self.local_type(local)?.2 == Some(ParamMode::Read) {
                        return Err(fail(self.function, "no se puede mover un parámetro read"));
                    }
                    let source = self.frame.local(local)?;
                    let destination = self.value_storage(call)?;
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line("jne .Lvega_option_unwrap_failure");
                    for index in 0..record_words(&expression.ty, self.drop_plans).unwrap_or(1) {
                        self.line(format!("movq {}, %rax", field(source, index + 1)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        if !self.expression(receiver)?.ty.is_copy() {
                            self.line(format!("movq $0, {}", field(source, index + 1)));
                        }
                    }
                    if !self.expression(receiver)?.ty.is_copy() {
                        self.line(format!("movq $0, {}", field(source, 0)));
                        pending_moves.remove(&local);
                    }
                    self.emitted.insert(receiver);
                } else {
                    self.emit_expression(receiver, pending_moves)?;
                    let source = self.value_storage(receiver)?;
                    let destination = self.value_storage(call)?;
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line("jne .Lvega_option_unwrap_failure");
                    for index in 0..record_words(&expression.ty, self.drop_plans).unwrap_or(1) {
                        self.line(format!("movq {}, %rax", field(source, index + 1)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        if !self.expression(receiver)?.ty.is_copy() {
                            self.line(format!("movq $0, {}", field(source, index + 1)));
                        }
                    }
                    if !self.expression(receiver)?.ty.is_copy() {
                        self.line(format!("movq $0, {}", field(source, 0)));
                    }
                }
                return Ok(None);
            }
            crate::resource_ir::ResourceCallable::Method { receiver, name }
                if name == "len"
                    && arguments.is_empty()
                    && is_supported_list_type(&self.expression(receiver)?.ty)
                    && expression.ty == Type::I64 =>
            {
                let list = self.list_storage(receiver)?;
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rax", field(list, LIST_I64_LEN)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rax", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
                return Ok(None);
            }
            crate::resource_ir::ResourceCallable::Named(name) => name,
            _ => {
                return Err(fail(
                    self.function,
                    "llamada de método sin lowering ASM Resource",
                ))
            }
        };
        Ok(Some(name))
    }
}
