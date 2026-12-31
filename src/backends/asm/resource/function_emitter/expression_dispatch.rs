use super::imports::{fail, field, BTreeSet, FrontendBinaryOp, FunctionEmitter, LocalId, ValueId};

enum ExpressionWork {
    Visit(ValueId),
    Emit(ValueId),
    BooleanLeft {
        id: ValueId,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
    },
    BooleanRight {
        id: ValueId,
        op: FrontendBinaryOp,
        right: ValueId,
        destination: isize,
        short: String,
        done: String,
    },
}

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_expression(
        &mut self,
        id: ValueId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let mut stack = vec![ExpressionWork::Visit(id)];
        let mut active = BTreeSet::new();
        let mut completed = BTreeSet::new();
        while let Some(work) = stack.pop() {
            match work {
                ExpressionWork::Visit(current) => {
                    if self.emitted.contains(&current) || completed.contains(&current) {
                        continue;
                    }
                    if !active.insert(current) {
                        return Err(fail(
                            self.function,
                            format!("ciclo al emitir Resource ValueId {}", current.0),
                        ));
                    }
                    let expression = self.expression(current)?.clone();
                    if let crate::resource_ir::ResourceValueOperation::Binary {
                        op: op @ (FrontendBinaryOp::And | FrontendBinaryOp::Or),
                        left,
                        right,
                    } = expression.kind
                    {
                        stack.push(ExpressionWork::BooleanLeft {
                            id: current,
                            op,
                            left,
                            right,
                        });
                        stack.push(ExpressionWork::Visit(left));
                    } else {
                        stack.push(ExpressionWork::Emit(current));
                        for operand in expression.kind.evaluation_operands().into_iter().rev() {
                            stack.push(ExpressionWork::Visit(operand));
                        }
                    }
                }
                ExpressionWork::Emit(current) => {
                    active.remove(&current);
                    if completed.insert(current) {
                        self.emit_expression_once(current, pending_moves)?;
                    }
                }
                ExpressionWork::BooleanLeft {
                    id,
                    op,
                    left,
                    right,
                } => {
                    let destination = self.value_storage(id)?;
                    let short = self.fresh_label("boolean_short");
                    let done = self.fresh_label("boolean_done");
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(left)?, 0)
                    ));
                    self.line("testq %rax, %rax");
                    match op {
                        FrontendBinaryOp::And => self.line(format!("je {short}")),
                        FrontendBinaryOp::Or => self.line(format!("jne {short}")),
                        _ => return Err(fail(self.function, "operador booleano inválido")),
                    }
                    stack.push(ExpressionWork::BooleanRight {
                        id,
                        op,
                        right,
                        destination,
                        short,
                        done,
                    });
                    stack.push(ExpressionWork::Visit(right));
                }
                ExpressionWork::BooleanRight {
                    id,
                    op,
                    right,
                    destination,
                    short,
                    done,
                } => {
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(right)?, 0)
                    ));
                    self.line("testq %rax, %rax");
                    self.line("setne %al");
                    self.line("movzbq %al, %rax");
                    self.line(format!("movq %rax, {}", field(destination, 0)));
                    self.line(format!("jmp {done}"));
                    self.label(short);
                    self.line(format!(
                        "movq ${}, {}",
                        i32::from(op == FrontendBinaryOp::Or),
                        field(destination, 0)
                    ));
                    self.label(done);
                    active.remove(&id);
                    completed.insert(id);
                    self.emitted.insert(id);
                }
            }
        }
        Ok(())
    }
}
