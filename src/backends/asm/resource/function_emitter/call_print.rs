use super::imports::{
    fail, field, BTreeSet, FunctionEmitter, LocalId, Type, ValueId, STRING_LEN, STRING_PTR,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_print_call(
        &mut self,
        name: &str,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<bool, String> {
        if name == "print" {
            if arguments.len() != 1 {
                return Err(fail(self.function, "print requiere un argumento"));
            }
            let argument = arguments[0];
            self.emit_expression(argument, pending_moves)?;
            match &self.expression(argument)?.ty {
                Type::String => {
                    let value = self.value_storage(argument)?;
                    let empty = self.fresh_label("print_string_empty");
                    self.line(format!("cmpq $0, {}", field(value, STRING_LEN)));
                    self.line(format!("je {empty}"));
                    self.line(format!("movq {}, %rdi", field(value, STRING_PTR)));
                    self.line("movq $1, %rsi");
                    self.line(format!("movq {}, %rdx", field(value, STRING_LEN)));
                    self.line("movq stdout@GOTPCREL(%rip), %rcx");
                    self.line("movq (%rcx), %rcx");
                    self.line("xorl %eax, %eax");
                    self.line("call fwrite@PLT");
                    self.label(empty);
                    self.line("movl $10, %edi");
                    self.line("call putchar@PLT");
                }
                Type::I64 => {
                    self.line(format!(
                        "movq {}, %rsi",
                        field(self.value_storage(argument)?, 0)
                    ));
                    self.line("leaq .Lvega_fmt_int(%rip), %rdi");
                    self.line("xorl %eax, %eax");
                    self.line("call printf@PLT");
                }
                Type::Bool => {
                    let is_true = self.fresh_label("print_true");
                    let done = self.fresh_label("print_bool_done");
                    self.line(format!(
                        "cmpq $0, {}",
                        field(self.value_storage(argument)?, 0)
                    ));
                    self.line(format!("jne {is_true}"));
                    self.line("leaq .Lvega_false(%rip), %rdi");
                    self.line("call puts@PLT");
                    self.line(format!("jmp {done}"));
                    self.label(is_true);
                    self.line("leaq .Lvega_true(%rip), %rdi");
                    self.line("call puts@PLT");
                    self.label(done);
                }
                other => return Err(fail(self.function, format!("print no soporta {:?}", other))),
            }
            return Ok(true);
        }
        Ok(false)
    }
}
