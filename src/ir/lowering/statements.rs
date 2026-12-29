use super::*;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn lower_statement(&mut self, statement: &Stmt) -> Option<Statement> {
        match &statement.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                value,
            } => {
                let value = self.lower_expression(value)?;
                if value.ty == ScalarType::Unit {
                    self.errors.push(format!(
                        "backend ASM (línea {}): no se puede almacenar Unit en '{}'",
                        statement.line, name
                    ));
                    return None;
                }
                if let Some(annotation) = ty {
                    match scalar_type(annotation) {
                        Ok(expected) if expected == value.ty => {}
                        Ok(_) => self.errors.push(format!(
                            "backend ASM (línea {}): tipo declarado incompatible para '{}'",
                            statement.line, name
                        )),
                        Err(error) => self
                            .errors
                            .push(format!("backend ASM (línea {}): {error}", statement.line)),
                    }
                }
                if self
                    .scopes
                    .last()
                    .is_some_and(|scope| scope.contains_key(name))
                {
                    self.errors.push(format!(
                        "backend ASM (línea {}): redeclaración de '{}' en el mismo ámbito",
                        statement.line, name
                    ));
                    return None;
                }
                let slot = self.locals.len();
                self.locals.push(value.ty);
                self.scopes
                    .last_mut()
                    .expect("siempre hay un ámbito")
                    .insert(
                        name.clone(),
                        Binding {
                            slot,
                            ty: value.ty,
                            mutable: *mutable,
                        },
                    );
                Some(Statement::Declare { slot, value })
            }
            StmtKind::Assign { target, value } => {
                let Expr::Name(name) = target else {
                    self.errors.push(format!(
                        "backend ASM (línea {}): solo se admite asignación a variables escalares",
                        statement.line
                    ));
                    return None;
                };
                let Some(binding) = self.lookup(name) else {
                    self.errors.push(format!(
                        "backend ASM (línea {}): variable '{}' no encontrada",
                        statement.line, name
                    ));
                    return None;
                };
                if !binding.mutable {
                    self.errors.push(format!(
                        "backend ASM (línea {}): '{}' no es mutable",
                        statement.line, name
                    ));
                }
                let value = self.lower_expression(value)?;
                if value.ty != binding.ty {
                    self.errors.push(format!(
                        "backend ASM (línea {}): asignación incompatible para '{}'",
                        statement.line, name
                    ));
                }
                Some(Statement::Assign {
                    slot: binding.slot,
                    value,
                })
            }
            StmtKind::Return(value) => {
                let value = match value {
                    Some(value) => {
                        let value = self.lower_expression(value)?;
                        if value.ty != self.signature.return_type {
                            self.errors.push(format!(
                                "backend ASM (línea {}): tipo de retorno incompatible en '{}'",
                                statement.line, self.function.name
                            ));
                        }
                        Some(value)
                    }
                    None => {
                        if self.signature.return_type != ScalarType::Unit {
                            self.errors.push(format!(
                                "backend ASM (línea {}): '{}' debe retornar un valor",
                                statement.line, self.function.name
                            ));
                        }
                        None
                    }
                };
                Some(Statement::Return(value))
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut lowered_branches = Vec::new();
                for (condition, body) in branches {
                    let condition = self.lower_expression(condition)?;
                    if condition.ty != ScalarType::Bool {
                        self.errors.push(format!(
                            "backend ASM (línea {}): la condición de if debe ser Bool",
                            statement.line
                        ));
                    }
                    self.scopes.push(HashMap::new());
                    let body = self.lower_block(body);
                    self.scopes.pop();
                    lowered_branches.push((condition, body));
                }
                let else_body = else_body.as_ref().map(|body| {
                    self.scopes.push(HashMap::new());
                    let body = self.lower_block(body);
                    self.scopes.pop();
                    body
                });
                Some(Statement::If {
                    branches: lowered_branches,
                    else_body,
                })
            }
            StmtKind::While { cond, body } => {
                let condition = self.lower_expression(cond)?;
                if condition.ty != ScalarType::Bool {
                    self.errors.push(format!(
                        "backend ASM (línea {}): la condición de while debe ser Bool",
                        statement.line
                    ));
                }
                self.loop_depth += 1;
                self.scopes.push(HashMap::new());
                let body = self.lower_block(body);
                self.scopes.pop();
                self.loop_depth -= 1;
                Some(Statement::While { condition, body })
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.errors.push(format!(
                        "backend ASM (línea {}): break fuera de un bucle",
                        statement.line
                    ));
                    None
                } else {
                    Some(Statement::Break)
                }
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.errors.push(format!(
                        "backend ASM (línea {}): continue fuera de un bucle",
                        statement.line
                    ));
                    None
                } else {
                    Some(Statement::Continue)
                }
            }
            StmtKind::Expr(expression) => {
                self.lower_expression(expression).map(Statement::Evaluate)
            }
            StmtKind::For { .. } => {
                self.errors.push(format!(
                    "backend ASM (línea {}): for todavía no está soportado",
                    statement.line
                ));
                None
            }
            StmtKind::Match { .. } => {
                self.errors.push(format!(
                    "backend ASM (línea {}): match todavía no está soportado",
                    statement.line
                ));
                None
            }
        }
    }
}
