use super::{
    Builder, FrontendExpressionKind, LoanId, LocalId, OwnershipEvent, OwnershipOperation,
    OwnershipTerminator, PlacePath, Type, ValueId,
};

impl<'a> Builder<'a> {
    pub(super) fn eval_expression(&mut self, id: ValueId) {
        let mut temporary_loans = Vec::new();
        let mut temporary_drops = Vec::new();
        self.eval_expression_inner(id, &mut temporary_loans, &mut temporary_drops, None);
        for loan in temporary_loans.into_iter().rev() {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
        for (local, ty) in temporary_drops.into_iter().rev() {
            self.emit(OwnershipEvent::Drop {
                place: PlacePath::root(local),
                ty,
            });
        }
    }

    pub(super) fn eval_expression_preserving(&mut self, id: ValueId) -> Option<LocalId> {
        let mut temporary_loans = Vec::new();
        let mut temporary_drops = Vec::new();
        self.eval_expression_inner(id, &mut temporary_loans, &mut temporary_drops, Some(id));
        for loan in temporary_loans.into_iter().rev() {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
        let preserved = self.temporary_values.get(&id).copied();
        for (local, ty) in temporary_drops.into_iter().rev() {
            if Some(local) != preserved {
                self.emit(OwnershipEvent::Drop {
                    place: PlacePath::root(local),
                    ty,
                });
            }
        }
        if let Some(local) = preserved {
            if let Some(scope) = self.scopes.last_mut() {
                scope.push(local);
            }
        }
        preserved
    }

    fn eval_expression_inner(
        &mut self,
        id: ValueId,
        temporary_loans: &mut Vec<LoanId>,
        temporary_drops: &mut Vec<(LocalId, Type)>,
        preserve_value: Option<ValueId>,
    ) {
        let Some(expression) = self.expression(id).cloned() else {
            self.errors
                .push(format!("ValueId {} inexistente en ownership CFG", id.0));
            return;
        };
        match &expression.kind {
            FrontendExpressionKind::Local(_) | FrontendExpressionKind::Field { .. } => {
                if let Some(place) = self.place_of(id) {
                    self.emit_access(&expression, place, temporary_loans);
                } else {
                    self.errors
                        .push(format!("lugar no representable para ValueId {}", id.0));
                }
            }
            FrontendExpressionKind::Index { index, .. } => {
                self.eval_expression_inner(*index, temporary_loans, temporary_drops, None);
                if let Some(place) = self.place_of(id) {
                    self.emit_access(&expression, place, temporary_loans);
                } else {
                    self.errors.push(format!(
                        "índice sobre lugar no representable para ValueId {}",
                        id.0
                    ));
                }
            }
            FrontendExpressionKind::Unary { operand, .. }
            | FrontendExpressionKind::Await(operand) => {
                self.eval_expression_inner(*operand, temporary_loans, temporary_drops, None);
            }
            FrontendExpressionKind::Try(operand) => {
                self.eval_expression_inner(*operand, temporary_loans, temporary_drops, None);
                let error_conversion = self.error_conversion_for(*operand);
                let success = self.new_block();
                let error = self.new_block();
                self.terminate(OwnershipTerminator::Try {
                    operand: *operand,
                    result: id,
                    error_conversion: error_conversion.clone(),
                    success,
                    error,
                });

                self.current = Some(error);
                for loan in temporary_loans.iter().rev() {
                    self.emit(OwnershipEvent::EndBorrow { loan: *loan });
                }
                // ? abandona también los bucles envolventes. Primero cierra
                // sus préstamos de iterable; después pueden destruirse los
                // temporales y los locales de los ámbitos abandonados.
                self.end_active_loop_loans();
                for (local, ty) in temporary_drops.iter().rev() {
                    self.emit(OwnershipEvent::Drop {
                        place: PlacePath::root(*local),
                        ty: ty.clone(),
                    });
                }
                self.cleanup_from(0);
                self.terminate(OwnershipTerminator::Propagate {
                    operand: *operand,
                    result: id,
                    error_conversion,
                });
                self.current = Some(success);
            }
            FrontendExpressionKind::Binary { left, right, .. } => {
                self.eval_expression_inner(*left, temporary_loans, temporary_drops, None);
                self.eval_expression_inner(*right, temporary_loans, temporary_drops, None);
            }
            FrontendExpressionKind::Call {
                callee, arguments, ..
            } => {
                match callee {
                    crate::frontend_model::FrontendCallable::Named(_) => {}
                    crate::frontend_model::FrontendCallable::Value(value) => {
                        self.eval_expression_inner(*value, temporary_loans, temporary_drops, None)
                    }
                    crate::frontend_model::FrontendCallable::Method { receiver, .. } => self
                        .eval_expression_inner(*receiver, temporary_loans, temporary_drops, None),
                }
                for argument in arguments {
                    self.eval_expression_inner(*argument, temporary_loans, temporary_drops, None);
                }
                // La llamada forma parte del orden de evaluación. Los eventos
                // Move/Borrow de argumentos quedan antes y la inicialización
                // del temporal de resultado queda después de Invoke.
                self.emit_operation(OwnershipOperation::Invoke { call: id });
            }
            FrontendExpressionKind::Lambda { body, .. } => {
                self.eval_expression_inner(*body, temporary_loans, temporary_drops, None)
            }
            FrontendExpressionKind::List(items) => {
                for item in items {
                    self.eval_expression_inner(*item, temporary_loans, temporary_drops, None);
                }
            }
            FrontendExpressionKind::Map(items) => {
                for (key, value) in items {
                    self.eval_expression_inner(*key, temporary_loans, temporary_drops, None);
                    self.eval_expression_inner(*value, temporary_loans, temporary_drops, None);
                }
            }
            FrontendExpressionKind::Bool(_)
            | FrontendExpressionKind::I64(_)
            | FrontendExpressionKind::F64Bits(_)
            | FrontendExpressionKind::String(_)
            | FrontendExpressionKind::Symbol(_) => {}
        }

        if let Some(local) = self.temporary_values.get(&id).copied() {
            let Some(decl) = self.function.locals.get(local.0 as usize) else {
                self.errors.push(format!(
                    "temporal propietario inexistente para ValueId {}",
                    id.0
                ));
                return;
            };
            let ty = decl.ty.clone();
            self.emit(OwnershipEvent::Init {
                place: PlacePath::root(local),
            });
            if preserve_value != Some(id) {
                self.emit_access(&expression, PlacePath::root(local), temporary_loans);
            }
            temporary_drops.push((local, ty));
        }
    }
}
