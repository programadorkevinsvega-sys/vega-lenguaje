use super::imports::{
    fail, field, FrontendBinaryOp, FunctionEmitter, ValueId, STRING_LEN, STRING_PTR,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_string_comparison(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let left = self.value_storage(left)?;
        let right = self.value_storage(right)?;
        let not_equal = self.fresh_label("string_not_equal");
        let done = self.fresh_label("string_compare_done");
        self.line(format!("movq {}, %rax", field(left, STRING_LEN)));
        self.line(format!("cmpq {}, %rax", field(right, STRING_LEN)));
        self.line(format!("jne {not_equal}"));
        self.line("testq %rax, %rax");
        self.line(format!("je {done}"));
        self.line(format!("movq {}, %rdi", field(left, STRING_PTR)));
        self.line(format!("movq {}, %rsi", field(right, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(left, STRING_LEN)));
        self.line("call memcmp@PLT");
        self.line("testl %eax, %eax");
        self.line(format!("je {done}"));
        self.label(not_equal);
        self.line("movq $0, %rax");
        let equal_done = self.fresh_label("string_compare_value");
        self.line(format!("jmp {equal_done}"));
        self.label(done);
        self.line("movq $1, %rax");
        self.label(equal_done);
        if op == FrontendBinaryOp::Ne {
            self.line("xorq $1, %rax");
        }
        self.line(format!("movq %rax, {}", field(destination, 0)));
        Ok(())
    }

    pub(super) fn emit_scalar_binary(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let left = self.value_storage(left)?;
        let right = self.value_storage(right)?;
        self.line(format!("movq {}, %rax", field(left, 0)));
        self.line(format!("movq {}, %rcx", field(right, 0)));
        match op {
            FrontendBinaryOp::Add | FrontendBinaryOp::Sub | FrontendBinaryOp::Mul => {
                self.line(match op {
                    FrontendBinaryOp::Add => "addq %rcx, %rax",
                    FrontendBinaryOp::Sub => "subq %rcx, %rax",
                    FrontendBinaryOp::Mul => "imulq %rcx, %rax",
                    _ => unreachable!(),
                });
                self.line("jo .Lvega_string_overflow");
            }
            FrontendBinaryOp::Eq
            | FrontendBinaryOp::Ne
            | FrontendBinaryOp::Lt
            | FrontendBinaryOp::Le
            | FrontendBinaryOp::Gt
            | FrontendBinaryOp::Ge => {
                self.line("cmpq %rcx, %rax");
                let instruction = match op {
                    FrontendBinaryOp::Eq => "sete",
                    FrontendBinaryOp::Ne => "setne",
                    FrontendBinaryOp::Lt => "setl",
                    FrontendBinaryOp::Le => "setle",
                    FrontendBinaryOp::Gt => "setg",
                    FrontendBinaryOp::Ge => "setge",
                    _ => unreachable!(),
                };
                self.line(format!("{instruction} %al"));
                self.line("movzbq %al, %rax");
            }
            FrontendBinaryOp::Div | FrontendBinaryOp::Rem => {
                return Err(fail(
                    self.function,
                    "Div/Rem aún no tienen lowering ASM String verificado",
                ))
            }
            FrontendBinaryOp::And | FrontendBinaryOp::Or => {
                return Err(fail(self.function, "operador booleano no soportado"))
            }
        }
        self.line(format!("movq %rax, {}", field(destination, 0)));
        Ok(())
    }
}
