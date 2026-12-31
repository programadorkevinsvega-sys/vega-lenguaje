use crate::ast::{Expr, Pattern, Stmt, StmtKind};
use crate::checker::OwnershipAccess;
use crate::verified_ir::{FrontendStatement, FrontendStatementKind};

use super::FunctionLowerer;
use super::{is_upper, FrontendPattern, Literal};

impl<'a> FunctionLowerer<'a> {
    pub(super) fn lower_statements(
        &mut self,
        statements: &[Stmt],
        scoped: bool,
    ) -> Vec<FrontendStatement> {
        self.lower_statements_with_tail(statements, scoped, false)
    }

    pub(super) fn lower_statements_with_tail(
        &mut self,
        statements: &[Stmt],
        scoped: bool,
        implicit_return: bool,
    ) -> Vec<FrontendStatement> {
        if scoped {
            self.push_scope();
        }
        let mut lowered = Vec::new();
        for (index, statement) in statements.iter().enumerate() {
            let is_tail = implicit_return && index + 1 == statements.len();
            if let Some(statement) = self.lower_statement(statement, is_tail) {
                lowered.push(statement);
            }
        }
        if scoped {
            self.pop_scope();
        }
        lowered
    }

    pub(super) fn lower_statement(
        &mut self,
        statement: &Stmt,
        implicit_return: bool,
    ) -> Option<FrontendStatement> {
        let kind = match &statement.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                value,
            } => {
                let value_id = self.lower_expression(value, None)?;
                let value_type = self.expression_ir(value_id)?.ty.clone();
                let local_type = self.binding_type(
                    name,
                    ty.as_ref()
                        .map(|annotation| self.type_ref(annotation))
                        .unwrap_or(value_type),
                );
                let local = self.add_local(name, local_type, *mutable, None);
                FrontendStatementKind::Declare {
                    local,
                    value: value_id,
                }
            }
            StmtKind::Assign { target, value } => {
                let value_id = self.lower_expression(value, None)?;
                match target {
                    Expr::Name(name) => match self.lookup_local(name) {
                        Some(local) => FrontendStatementKind::AssignLocal {
                            local,
                            value: value_id,
                        },
                        None => {
                            let value_type = self.expression_ir(value_id)?.ty.clone();
                            let local = self.add_local(name, value_type, false, None);
                            FrontendStatementKind::Declare {
                                local,
                                value: value_id,
                            }
                        }
                    },
                    _ => {
                        let target_id =
                            self.lower_expression(target, Some(OwnershipAccess::Mut))?;
                        FrontendStatementKind::AssignPlace {
                            target: target_id,
                            value: value_id,
                        }
                    }
                }
            }
            StmtKind::Return(value) => FrontendStatementKind::Return(match value {
                Some(expression) => Some(self.lower_expression(expression, None)?),
                None => None,
            }),
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut lowered_branches = Vec::new();
                for (condition, body) in branches {
                    let condition = self.lower_expression(condition, None)?;
                    let body = self.lower_statements_with_tail(body, true, implicit_return);
                    lowered_branches.push((condition, body));
                }
                let else_body = else_body
                    .as_ref()
                    .map(|body| self.lower_statements_with_tail(body, true, implicit_return));
                FrontendStatementKind::If {
                    branches: lowered_branches,
                    else_body,
                }
            }
            StmtKind::While { cond, body } => {
                let condition = self.lower_expression(cond, None)?;
                self.loop_depth += 1;
                let body = self.lower_statements(body, true);
                self.loop_depth -= 1;
                FrontendStatementKind::While { condition, body }
            }
            StmtKind::For {
                pattern,
                mutable,
                iter,
                body,
            } => {
                let iterable = self.lower_expression(iter, None)?;
                self.loop_depth += 1;
                self.push_scope();
                let pattern = self.lower_pattern(pattern);
                let body = self.lower_statements(body, false);
                self.pop_scope();
                self.loop_depth -= 1;
                FrontendStatementKind::For {
                    pattern,
                    mutable: *mutable,
                    iterable,
                    body,
                }
            }
            StmtKind::Match { scrutinee, arms } => {
                let scrutinee = self.lower_expression(scrutinee, None)?;
                let mut lowered_arms = Vec::new();
                for arm in arms {
                    self.push_scope();
                    let pattern = self.lower_pattern(&arm.pattern);
                    let body = self.lower_statements_with_tail(&arm.body, false, implicit_return);
                    self.pop_scope();
                    lowered_arms.push((pattern, body));
                }
                FrontendStatementKind::Match {
                    scrutinee,
                    arms: lowered_arms,
                }
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.errors
                        .push(self.diagnostic("break fuera de un bucle durante lowering"));
                }
                FrontendStatementKind::Break
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.errors
                        .push(self.diagnostic("continue fuera de un bucle durante lowering"));
                }
                FrontendStatementKind::Continue
            }
            StmtKind::Expr(expression) => {
                let value = self.lower_expression(expression, None)?;
                if implicit_return {
                    FrontendStatementKind::Return(Some(value))
                } else {
                    FrontendStatementKind::Evaluate(value)
                }
            }
        };
        Some(FrontendStatement { kind })
    }

    pub(super) fn lower_pattern(&mut self, pattern: &Pattern) -> FrontendPattern {
        match pattern {
            Pattern::Wildcard => FrontendPattern::Wildcard,
            Pattern::Lit(Literal::Bool(value)) => FrontendPattern::Bool(*value),
            Pattern::Lit(Literal::Int(value)) => FrontendPattern::I64(*value),
            Pattern::Lit(Literal::Float(value)) => FrontendPattern::F64Bits(value.to_bits()),
            Pattern::Lit(Literal::Str(value)) => FrontendPattern::String(value.clone()),
            Pattern::Bind(name) if is_upper(name) => FrontendPattern::Variant {
                name: name.clone(),
                args: Vec::new(),
            },
            Pattern::Bind(name) => {
                let ty = self.local_type_from_facts(name);
                let local = self.add_local(name, ty, false, None);
                FrontendPattern::Bind(local)
            }
            Pattern::Variant { name, args } => FrontendPattern::Variant {
                name: name.clone(),
                args: args.iter().map(|arg| self.lower_pattern(arg)).collect(),
            },
        }
    }
}
