use super::{
    Builder, FrontendStatement, FrontendStatementKind, OwnershipEvent, OwnershipOperation,
    OwnershipTerminator, PlacePath, Type,
};

impl<'a> Builder<'a> {
    pub(super) fn lower_statement(&mut self, statement: &FrontendStatement) {
        match &statement.kind {
            FrontendStatementKind::Declare { local, value } => {
                let temporary = self.eval_expression_preserving(*value);
                if let Some(temporary) = temporary {
                    self.emit(OwnershipEvent::Move {
                        place: PlacePath::root(temporary),
                    });
                }
                self.emit(OwnershipEvent::Init {
                    place: PlacePath::root(*local),
                });
                if self
                    .expression(*value)
                    .is_some_and(|expr| expr.ty.is_reference())
                {
                    self.start_persistent_view(*local, *value);
                }
                if let Some(scope) = self.scopes.last_mut() {
                    scope.push(*local);
                }
                self.emit_operation(OwnershipOperation::Declare {
                    local: *local,
                    value: *value,
                });
            }
            FrontendStatementKind::AssignLocal { local, value } => {
                let temporary = self.eval_expression_preserving(*value);
                if let Some(previous) = self.holder_loan_ids.remove(local) {
                    self.emit(OwnershipEvent::EndBorrowIfActive { loan: previous });
                }
                self.view_origins.remove(local);
                if let Some(decl) = self
                    .function
                    .locals
                    .get(local.0 as usize)
                    .filter(|decl| decl.ty.is_resource())
                {
                    self.emit(OwnershipEvent::Drop {
                        place: PlacePath::root(*local),
                        ty: decl.ty.clone(),
                    });
                }
                if let Some(temporary) = temporary {
                    self.emit(OwnershipEvent::Move {
                        place: PlacePath::root(temporary),
                    });
                }
                self.emit(OwnershipEvent::Init {
                    place: PlacePath::root(*local),
                });
                if self
                    .expression(*value)
                    .is_some_and(|expr| expr.ty.is_reference())
                {
                    self.start_persistent_view(*local, *value);
                }
                self.emit_operation(OwnershipOperation::AssignLocal {
                    local: *local,
                    value: *value,
                });
            }
            FrontendStatementKind::AssignPlace { target, value } => {
                let temporary = self.eval_expression_preserving(*value);
                if let Some(place) = self.place_of(*target) {
                    if let Some(temporary) = temporary {
                        self.emit(OwnershipEvent::Move {
                            place: PlacePath::root(temporary),
                        });
                    }
                    if let Some(ty) = self
                        .expression(*target)
                        .map(|expr| expr.ty.clone())
                        .filter(Type::is_resource)
                    {
                        self.emit(OwnershipEvent::Drop {
                            place: place.clone(),
                            ty,
                        });
                    }
                    self.emit(OwnershipEvent::Init { place });
                    self.emit_operation(OwnershipOperation::AssignPlace {
                        target: *target,
                        value: *value,
                    });
                } else {
                    self.errors.push(format!(
                        "asignación a lugar no representable en ownership CFG: ValueId {}",
                        target.0
                    ));
                }
            }
            FrontendStatementKind::Return(value) => {
                if let Some(value) = value {
                    if let Some(temporary) = self.eval_expression_preserving(*value) {
                        self.emit(OwnershipEvent::Move {
                            place: PlacePath::root(temporary),
                        });
                    }
                }
                self.end_active_loop_loans();
                self.cleanup_from(0);
                self.terminate(OwnershipTerminator::Return(*value));
            }
            FrontendStatementKind::If {
                branches,
                else_body,
            } => {
                self.lower_if(branches, else_body.as_deref());
            }
            FrontendStatementKind::While { condition, body } => {
                self.lower_while(*condition, body);
            }
            FrontendStatementKind::For {
                pattern,
                mutable,
                iterable,
                body,
            } => {
                self.lower_for(pattern, *mutable, *iterable, body);
            }
            FrontendStatementKind::Match { scrutinee, arms } => {
                self.lower_match(*scrutinee, arms);
            }
            FrontendStatementKind::Break => {
                if let Some(targets) = self.loops.last().cloned() {
                    self.cleanup_from(targets.cleanup_depth);
                    self.terminate(OwnershipTerminator::Jump(targets.break_block));
                } else {
                    self.errors
                        .push("break fuera de un bucle en ownership CFG".to_string());
                    self.terminate(OwnershipTerminator::Unreachable);
                }
            }
            FrontendStatementKind::Continue => {
                if let Some(targets) = self.loops.last().cloned() {
                    self.cleanup_from(targets.cleanup_depth);
                    self.terminate(OwnershipTerminator::Jump(targets.continue_block));
                } else {
                    self.errors
                        .push("continue fuera de un bucle en ownership CFG".to_string());
                    self.terminate(OwnershipTerminator::Unreachable);
                }
            }
            FrontendStatementKind::Evaluate(value) => {
                self.eval_expression(*value);
                self.emit_operation(OwnershipOperation::Evaluate(*value));
            }
        }
    }
}
