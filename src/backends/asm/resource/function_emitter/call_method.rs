use super::imports::{
    field, is_list_i64, is_supported_list_type, is_supported_option_type, is_supported_result_type,
    BTreeSet, FunctionEmitter, LocalId, Type, ValueId, LIST_I64_ACTIVE, LIST_I64_CAP, LIST_I64_LEN,
    STRING_LEN,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_builtin_method_call(
        &mut self,
        call: ValueId,
        expression: &crate::resource_ir::ResourceValue,
        callee: &crate::resource_ir::ResourceCallable,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<bool, String> {
        if let crate::resource_ir::ResourceCallable::Method { receiver, name } = &callee {
            if name == "to_int" {
                self.emit_string_to_int(call, *receiver, arguments, pending_moves)?;
                return Ok(true);
            }
            if name == "len"
                && arguments.is_empty()
                && self.expression(*receiver)?.ty == Type::String
                && expression.ty == Type::I64
            {
                self.emit_expression(*receiver, pending_moves)?;
                let source = self.value_storage(*receiver)?;
                let destination = self.value_storage(call)?;
                self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("movq %rax, {}", field(destination, 0)));
                return Ok(true);
            }
            let receiver_type = self.expression(*receiver)?.ty.clone();
            if matches!(name.as_str(), "is_some" | "is_none")
                && arguments.is_empty()
                && is_supported_option_type(&receiver_type)
                && expression.ty == Type::Bool
            {
                self.emit_expression(*receiver, pending_moves)?;
                let source = self.value_storage(*receiver)?;
                let destination = self.value_storage(call)?;
                self.line(format!("cmpq $0, {}", field(source, 0)));
                let none = self.fresh_label("option_predicate_none");
                let done = self.fresh_label("option_predicate_done");
                self.line(format!("je {none}"));
                self.line(format!("cmpq $1, {}", field(source, 0)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!(
                    "movq ${}, {}",
                    i32::from(name == "is_some"),
                    field(destination, 0)
                ));
                self.line(format!("jmp {done}"));
                self.label(none);
                self.line(format!(
                    "movq ${}, {}",
                    i32::from(name == "is_none"),
                    field(destination, 0)
                ));
                self.label(done);
                return Ok(true);
            }
            if name == "is_empty"
                && arguments.is_empty()
                && is_supported_list_type(&receiver_type)
                && expression.ty == Type::Bool
            {
                let list = self.list_storage(*receiver)?;
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rax", field(list, LIST_I64_LEN)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rax", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line("testq %rax, %rax");
                self.line("sete %al");
                self.line("movzbq %al, %rax");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
                return Ok(true);
            }
            if name == "contains"
                && arguments.len() == 1
                && is_list_i64(&receiver_type)
                && self.expression(arguments[0])?.ty == Type::I64
                && expression.ty == Type::Bool
            {
                let list = self.list_storage(*receiver)?;
                let argument = arguments[0];
                self.emit_expression(argument, pending_moves)?;
                let needle = field(self.value_storage(argument)?, 0);
                let found = self.fresh_label("list_contains_found");
                let next = self.fresh_label("list_contains_next");
                let done = self.fresh_label("list_contains_done");
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rcx", field(list, LIST_I64_LEN)));
                self.line("testq %rcx, %rcx");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rcx", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rsi", needle));
                self.line("xorq %rdx, %rdx");
                self.label(next.clone());
                self.line("cmpq %rcx, %rdx");
                self.line(format!("jae {done}"));
                self.line(format!("movq {}, %r10", field(list, 0)));
                self.line("testq %r10, %r10");
                self.line("je .Lvega_string_invalid_owner");
                self.line("cmpq (%r10,%rdx,8), %rsi");
                self.line(format!("je {found}"));
                self.line("incq %rdx");
                self.line(format!("jmp {next}"));
                self.label(found);
                self.line(format!("movq $1, {}", field(self.value_storage(call)?, 0)));
                self.line(format!("jmp {done}_store"));
                self.label(done.clone());
                self.line(format!("movq $0, {}", field(self.value_storage(call)?, 0)));
                self.label(format!("{done}_store"));
                return Ok(true);
            }
            if matches!(name.as_str(), "is_ok" | "is_err")
                && arguments.is_empty()
                && expression.ty == Type::Bool
            {
                let receiver_ty = self.expression(*receiver)?.ty.clone();
                if is_supported_result_type(&receiver_ty, self.drop_plans) {
                    self.emit_expression(*receiver, pending_moves)?;
                    let source = self.value_storage(*receiver)?;
                    self.line(format!("cmpq $0, {}", field(source, 0)));
                    self.line("je 1f");
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line("jne .Lvega_string_invalid_owner");
                    self.line(format!(
                        "movq ${}, {}",
                        i32::from(name == "is_ok"),
                        field(self.value_storage(call)?, 0)
                    ));
                    self.line("jmp 2f");
                    self.line("1:");
                    self.line(format!(
                        "movq ${}, {}",
                        i32::from(name == "is_err"),
                        field(self.value_storage(call)?, 0)
                    ));
                    self.line("2:");
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
