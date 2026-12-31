use super::imports::{
    fail, field, frame_width, is_supported_option_type, option_payload_type, owner_kind,
    record_words, BTreeSet, FunctionEmitter, LocalId, Type, ValueId,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_named_builtin_call(
        &mut self,
        call: ValueId,
        expression: &crate::resource_ir::ResourceValue,
        callee: &crate::resource_ir::ResourceCallable,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<bool, String> {
        if matches!(&callee, crate::resource_ir::ResourceCallable::Named(name) if name == "to_string")
            && arguments.len() == 1
            && expression.ty == Type::String
            && matches!(&self.expression(arguments[0])?.ty, Type::I64 | Type::Bool)
        {
            let argument = arguments[0];
            self.emit_expression(argument, pending_moves)?;
            let owner = self.owner_for(call)?;
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            self.line(format!(
                "movq {}, %rsi",
                field(self.value_storage(argument)?, 0)
            ));
            self.line(format!("movq ${}, %rdx", owner.function));
            self.line(format!("movq ${}, %rcx", owner.index));
            self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
            self.line(if self.expression(argument)?.ty == Type::I64 {
                "call lg_string_from_i64"
            } else {
                "call lg_string_from_bool"
            });
            self.emitted.insert(call);
            return Ok(true);
        }
        if matches!(&callee, crate::resource_ir::ResourceCallable::Named(name) if name == "error") {
            self.emit_error_value(call, arguments, pending_moves)?;
            return Ok(true);
        }
        if let crate::resource_ir::ResourceCallable::Named(name) = &callee {
            if name == "Some" {
                let payload = option_payload_type(&expression.ty)
                    .filter(|_| is_supported_option_type(&expression.ty))
                    .ok_or_else(|| fail(self.function, "Some requiere Option con payload ASM"))?;
                if arguments.len() != 1 || self.expression(arguments[0])?.ty != *payload {
                    return Err(fail(
                        self.function,
                        "Some no coincide con el payload Option",
                    ));
                }
                let argument = arguments[0];
                self.emit_expression(argument, pending_moves)?;
                let destination = self.value_storage(call)?;
                self.line(format!("movq $1, {}", field(destination, 0)));
                for index in 0..record_words(payload, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Some sin layout"))?
                {
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(argument)?, index)
                    ));
                    self.line(format!("movq %rax, {}", field(destination, index + 1)));
                }
                return Ok(true);
            }
            if name == "None" {
                if !arguments.is_empty()
                    || option_payload_type(&expression.ty)
                        .is_none_or(|_| !is_supported_option_type(&expression.ty))
                {
                    return Err(fail(self.function, "None requiere Option sin argumentos"));
                }
                let destination = self.value_storage(call)?;
                for index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(destination, index)));
                }
                return Ok(true);
            }
        }
        Ok(false)
    }
}
