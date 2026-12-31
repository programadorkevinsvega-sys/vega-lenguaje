use std::collections::{BTreeMap, BTreeSet};

use super::{
    FrontendBorrowContract, FrontendExpression, FrontendFunction, LoanId, LocalId, OwnershipCfg,
    PlacePath, ValueId,
};
use crate::frontend_model::Type;

#[derive(Clone, Debug)]
pub(super) struct PersistentLoan {
    pub(super) id: LoanId,
    pub(super) holder: LocalId,
    pub(super) block: u32,
}

pub(super) struct Builder<'a> {
    pub(super) function: &'a FrontendFunction,
    pub(super) functions: &'a [FrontendFunction],
    pub(super) borrow_contracts: &'a [FrontendBorrowContract],
    pub(super) from_conversions: &'a [crate::frontend_model::FrontendFromConversion],
    pub(super) cfg: OwnershipCfg,
    pub(super) current: Option<u32>,
    pub(super) scopes: Vec<Vec<LocalId>>,
    pub(super) loops: Vec<LoopTargets>,
    pub(super) next_loan: u32,
    pub(super) persistent_loans: Vec<PersistentLoan>,
    pub(super) holder_loan_ids: BTreeMap<LocalId, LoanId>,
    pub(super) view_origins: BTreeMap<LocalId, BTreeSet<PlacePath>>,
    pub(super) temporary_values: BTreeMap<ValueId, LocalId>,
    pub(super) edge_cleanup_blocks: BTreeMap<(u32, u32), u32>,
    pub(super) errors: Vec<String>,
}

#[derive(Clone)]
pub(super) struct LoopTargets {
    pub(super) break_block: u32,
    pub(super) continue_block: u32,
    pub(super) cleanup_depth: usize,
    pub(super) end_loans: Vec<LoanId>,
}

pub(super) fn persistent_borrow_kind(
    expression: &FrontendExpression,
) -> crate::frontend_model::BorrowKind {
    match &expression.ty {
        Type::Ref { kind, .. } => *kind,
        _ if expression.access == crate::frontend_model::FrontendAccess::Mut => {
            crate::frontend_model::BorrowKind::Mutable
        }
        _ => crate::frontend_model::BorrowKind::Shared,
    }
}
