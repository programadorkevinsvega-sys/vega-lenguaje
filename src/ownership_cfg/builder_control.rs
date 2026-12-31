use super::pattern_bindings::collect_pattern_bindings;
use super::{
    Builder, FrontendPattern, FrontendStatement, LoopTargets, OwnershipEvent, OwnershipTerminator,
    PlacePath, ValueId,
};

impl<'a> Builder<'a> {
    pub(super) fn lower_if(
        &mut self,
        branches: &[(ValueId, Vec<FrontendStatement>)],
        else_body: Option<&[FrontendStatement]>,
    ) {
        if branches.is_empty() {
            if let Some(body) = else_body {
                self.lower_scope(body, &[]);
            }
            return;
        }
        let merge = self.new_block();
        let mut test_block = self.current.take().expect("if necesita bloque actual");
        let mut merge_has_predecessor = false;

        for (condition, body) in branches {
            self.current = Some(test_block);
            self.eval_expression(*condition);
            let then_block = self.new_block();
            let next_test = self.new_block();
            self.terminate(OwnershipTerminator::Branch {
                condition: *condition,
                then_block,
                else_block: next_test,
            });

            self.current = Some(then_block);
            self.lower_scope(body, &[]);
            if self.current.is_some() {
                self.jump_to(merge);
                merge_has_predecessor = true;
            }
            test_block = next_test;
        }

        self.current = Some(test_block);
        if let Some(body) = else_body {
            self.lower_scope(body, &[]);
            if self.current.is_some() {
                self.jump_to(merge);
                merge_has_predecessor = true;
            }
        } else {
            self.jump_to(merge);
            merge_has_predecessor = true;
        }

        self.current = if merge_has_predecessor {
            Some(merge)
        } else {
            None
        };
    }

    pub(super) fn lower_while(&mut self, condition: ValueId, body: &[FrontendStatement]) {
        let condition_block = self.new_block();
        let body_block = self.new_block();
        let exit_block = self.new_block();
        self.jump_to(condition_block);

        self.current = Some(condition_block);
        self.eval_expression(condition);
        self.terminate(OwnershipTerminator::Branch {
            condition,
            then_block: body_block,
            else_block: exit_block,
        });

        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: condition_block,
            cleanup_depth: self.scopes.len(),
            end_loans: Vec::new(),
        });
        self.current = Some(body_block);
        self.lower_scope(body, &[]);
        if self.current.is_some() {
            self.jump_to(condition_block);
        }
        self.loops.pop();
        self.current = Some(exit_block);
    }

    pub(super) fn lower_for(
        &mut self,
        pattern: &FrontendPattern,
        mutable: bool,
        iterable: ValueId,
        body: &[FrontendStatement],
    ) {
        let iterable_temporary = self.eval_expression_preserving(iterable);
        let iterator_loan = self.place_of(iterable).map(|origin| {
            let loan = self.new_loan();
            if mutable {
                self.emit(OwnershipEvent::BorrowMut {
                    loan,
                    origin,
                    holder: None,
                });
            } else {
                self.emit(OwnershipEvent::BorrowShared {
                    loan,
                    origin,
                    holder: None,
                });
            }
            loan
        });
        let condition_block = self.new_block();
        let body_block = self.new_block();
        let exit_block = self.new_block();
        self.jump_to(condition_block);

        self.current = Some(condition_block);
        self.terminate(OwnershipTerminator::ForNext {
            iterable,
            pattern: pattern.clone(),
            mutable,
            body: body_block,
            exit: exit_block,
        });

        let mut bound = Vec::new();
        collect_pattern_bindings(pattern, &mut bound);
        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: condition_block,
            cleanup_depth: self.scopes.len(),
            end_loans: iterator_loan.into_iter().collect(),
        });
        self.current = Some(body_block);
        for local in &bound {
            self.emit(OwnershipEvent::Init {
                place: PlacePath::root(*local),
            });
        }
        self.lower_scope(body, &bound);
        if self.current.is_some() {
            self.jump_to(condition_block);
        }
        self.loops.pop();
        self.current = Some(exit_block);
        if let Some(loan) = iterator_loan {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
        if let Some(local) = iterable_temporary {
            if let Some(ty) = self
                .function
                .locals
                .get(local.0 as usize)
                .map(|decl| decl.ty.clone())
            {
                self.emit(OwnershipEvent::Drop {
                    place: PlacePath::root(local),
                    ty,
                });
            }
            if let Some(scope) = self.scopes.last_mut() {
                scope.retain(|candidate| *candidate != local);
            }
        }
    }

    pub(super) fn lower_match(
        &mut self,
        scrutinee: ValueId,
        arms: &[(FrontendPattern, Vec<FrontendStatement>)],
    ) {
        let scrutinee_temporary = self.eval_expression_preserving(scrutinee);
        if arms.is_empty() {
            self.cleanup_from(0);
            self.terminate(OwnershipTerminator::Unreachable);
            return;
        }
        let merge = self.new_block();
        let arm_blocks: Vec<u32> = arms.iter().map(|_| self.new_block()).collect();
        let fallback = self.new_block();
        self.terminate(OwnershipTerminator::Match {
            scrutinee,
            arms: arms
                .iter()
                .zip(&arm_blocks)
                .map(|((pattern, _), block)| (pattern.clone(), *block))
                .collect(),
            otherwise: fallback,
        });

        let scrutinee_place = self.place_of(scrutinee);
        let mut merge_has_predecessor = false;
        for ((pattern, body), block) in arms.iter().zip(arm_blocks) {
            self.current = Some(block);
            let mut bound = Vec::new();
            collect_pattern_bindings(pattern, &mut bound);
            self.lower_pattern_ownership(pattern, scrutinee_place.clone());
            self.lower_scope(body, &bound);
            if self.current.is_some() {
                self.jump_to(merge);
                merge_has_predecessor = true;
            }
        }

        self.current = Some(fallback);
        self.end_active_loop_loans();
        self.cleanup_from(0);
        self.terminate(OwnershipTerminator::Unreachable);

        self.current = if merge_has_predecessor {
            Some(merge)
        } else {
            None
        };
        if self.current.is_some() {
            if let Some(local) = scrutinee_temporary {
                if let Some(ty) = self
                    .function
                    .locals
                    .get(local.0 as usize)
                    .map(|decl| decl.ty.clone())
                {
                    self.emit(OwnershipEvent::Drop {
                        place: PlacePath::root(local),
                        ty,
                    });
                }
                if let Some(scope) = self.scopes.last_mut() {
                    scope.retain(|candidate| *candidate != local);
                }
            }
        }
    }
}
