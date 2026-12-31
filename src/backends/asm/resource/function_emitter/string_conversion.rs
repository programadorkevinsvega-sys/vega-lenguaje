use super::imports::{
    fail, field, frame_width, is_error_type, is_supported_result_type, result_types, BTreeSet,
    FunctionEmitter, LocalId, Type, ValueId, STRING_LEN, STRING_PTR,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_string_to_int(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let result_type = self.expression(call)?.ty.clone();
        let receiver_type = self.expression(receiver)?.ty.clone();
        if receiver_type != Type::String
            || !arguments.is_empty()
            || !matches!(
                result_types(&result_type),
                Some((Type::I64, error)) if is_error_type(error)
            )
            || !is_supported_result_type(&result_type, self.drop_plans)
        {
            return Err(fail(
                self.function,
                "String.to_int requiere Result[Int, Error] con Drop ASM verificado",
            ));
        }
        self.emit_expression(receiver, pending_moves)?;
        let source = self.value_storage(receiver)?;
        let destination = self.value_storage(call)?;
        let parse_ok = self.fresh_label("to_int_ok");
        let parse_failed = self.fresh_label("to_int_failed");
        let complete = self.fresh_label("to_int_complete");
        let error_len = "texto no es un entero valido".len();
        self.line("subq $64, %rsp");
        self.line(format!("leaq {}(%rbp), %rax", destination));
        self.line("movq %rax, 0(%rsp)");
        self.line(format!("movq {}, %rax", field(source, STRING_PTR)));
        self.line("movq %rax, 24(%rsp)");
        self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
        self.line("testq %rax, %rax");
        self.line("js .Lvega_string_invalid_owner");
        self.line("movq %rax, 32(%rsp)");
        self.line("addq $1, %rax");
        self.line("jo .Lvega_string_overflow");
        self.line("movq %rax, %rdi");
        self.line("call malloc@PLT");
        self.line("testq %rax, %rax");
        self.line("je .Lvega_string_alloc_failure");
        self.line("movq %rax, 8(%rsp)");
        self.line("movq 32(%rsp), %rdx");
        self.line("testq %rdx, %rdx");
        let copy_done = self.fresh_label("to_int_copy_done");
        self.line(format!("je {copy_done}"));
        self.line("movq 8(%rsp), %rdi");
        self.line("movq 24(%rsp), %rsi");
        self.line("call memcpy@PLT");
        self.label(copy_done);
        self.line("movq 8(%rsp), %rax");
        self.line("movq 32(%rsp), %rcx");
        self.line("movb $0, (%rax,%rcx)");
        self.line("call __errno_location@PLT");
        self.line("movl $0, (%rax)");
        self.line("movq 8(%rsp), %rdi");
        self.line("leaq 40(%rsp), %rsi");
        self.line("movl $10, %edx");
        self.line("call strtoll@PLT");
        self.line("movq %rax, 16(%rsp)");
        self.line("movq 40(%rsp), %rcx");
        self.line("cmpq 8(%rsp), %rcx");
        self.line(format!("je {parse_failed}"));
        self.line("cmpb $0, (%rcx)");
        self.line(format!("jne {parse_failed}"));
        self.line("call __errno_location@PLT");
        self.line("cmpl $34, (%rax)");
        self.line(format!("jne {parse_ok}"));
        self.line(format!("jmp {parse_failed}"));
        self.label(parse_ok);
        self.line("movq 0(%rsp), %r10");
        self.line("movq $1, 0(%r10)");
        self.line("movq 16(%rsp), %rax");
        self.line("movq %rax, 8(%r10)");
        self.line(format!("jmp {complete}"));
        self.label(parse_failed);
        self.line("movq 0(%rsp), %r10");
        for index in 0..frame_width(&result_type, None, self.drop_plans) {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
        self.line("movq $0, 0(%r10)");
        self.line("leaq .Lvega_parse_error(%rip), %rax");
        self.line("movq %rax, 8(%r10)");
        self.line(format!("movq ${error_len}, 16(%r10)"));
        self.line("movq $0, 24(%r10)");
        self.line("movq $0, 32(%r10)");
        self.line("movq $0, 40(%r10)");
        self.line("movq $0, 48(%r10)");
        self.line("movq $1, 56(%r10)");
        self.label(complete);
        self.line("movq 8(%rsp), %rdi");
        self.line("call free@PLT");
        self.line("addq $64, %rsp");
        self.emitted.insert(call);
        Ok(())
    }
}
