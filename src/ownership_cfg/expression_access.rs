use super::{
    persistent_borrow_kind, Builder, FrontendExpression, LoanId, LocalId, OwnershipEvent,
    PersistentLoan, PlacePath, ValueId,
};

impl<'a> Builder<'a> {
    pub(super) fn emit_access(
        &mut self,
        expression: &FrontendExpression,
        place: PlacePath,
        temporary_loans: &mut Vec<LoanId>,
    ) {
        use crate::frontend_model::FrontendAccess;
        match expression.access {
            FrontendAccess::Own if !expression.ty.is_copy() => {
                self.emit(OwnershipEvent::Move { place });
            }
            FrontendAccess::Mut => {
                let loan = self.new_loan();
                self.emit(OwnershipEvent::BorrowMut {
                    loan,
                    origin: place,
                    holder: None,
                });
                temporary_loans.push(loan);
            }
            FrontendAccess::Read if expression.ty.is_resource() => {
                let loan = self.new_loan();
                self.emit(OwnershipEvent::BorrowShared {
                    loan,
                    origin: place,
                    holder: None,
                });
                temporary_loans.push(loan);
            }
            FrontendAccess::Read | FrontendAccess::Own => {
                self.emit(OwnershipEvent::Read { place });
            }
        }
    }

    pub(super) fn new_loan(&mut self) -> LoanId {
        let id = LoanId(self.next_loan);
        self.next_loan += 1;
        id
    }

    pub(super) fn start_persistent_view(&mut self, holder: LocalId, value: ValueId) {
        let Some(origin) = self.borrow_origin(value) else {
            self.errors.push(format!(
                "no se puede demostrar el origen del préstamo que inicializa '{}'",
                self.function
                    .locals
                    .get(holder.0 as usize)
                    .map_or("?", |local| local.name.as_str())
            ));
            return;
        };
        // Cada asignación de una vista crea una nueva generación. No se
        // reutiliza el LoanId de una generación anterior.
        if let Some(previous) = self.holder_loan_ids.remove(&holder) {
            self.emit(OwnershipEvent::EndBorrowIfActive { loan: previous });
        }
        self.view_origins.remove(&holder);

        let Some(expression) = self.expression(value) else {
            self.errors.push(format!(
                "ValueId {} inexistente al crear una vista persistente",
                value.0
            ));
            return;
        };
        let kind = persistent_borrow_kind(expression);
        let loan = self.new_loan();
        self.holder_loan_ids.insert(holder, loan);
        match kind {
            crate::frontend_model::BorrowKind::Shared => self.emit(OwnershipEvent::BorrowShared {
                loan,
                origin: origin.clone(),
                holder: Some(holder),
            }),
            crate::frontend_model::BorrowKind::Mutable => self.emit(OwnershipEvent::BorrowMut {
                loan,
                origin: origin.clone(),
                holder: Some(holder),
            }),
        }
        if let Some(block) = self.current {
            self.persistent_loans.push(PersistentLoan {
                id: loan,
                holder,
                block,
            });
        }
        self.view_origins.entry(holder).or_default().insert(origin);
    }
}
