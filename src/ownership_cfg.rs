//! CFG explícito de ownership para la IR frontend de Vega.
//!
//! Este CFG es independiente del AST y de los generadores. El lowering
//! conserva decisiones tipadas del frontend, pero el verificador vuelve a
//! comprobar inicialización, movimiento, préstamos, uniones y limpieza.

use crate::frontend_model::{
    FrontendBorrowContract, FrontendExpression, FrontendExpressionKind, FrontendFunction,
    FrontendPattern, FrontendStatement, FrontendStatementKind, LocalId, ParamMode, Type, ValueId,
};

/// Public CFG data types, kept independent from construction and verification.
pub(crate) use crate::frontend_model::ownership_cfg as model;
pub(crate) use model::{
    LoanId, OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction, OwnershipOperation,
    OwnershipTerminator, PlacePath, Projection,
};

impl PlacePath {
    pub(super) fn project(&self, projection: Projection) -> Self {
        let mut place = self.clone();
        place.projections.push(projection);
        place
    }
}

mod builder;
use builder::{persistent_borrow_kind, Builder, LoopTargets, PersistentLoan};
mod flow_state;
use flow_state::{ActiveLoan, FlowState, LoanKind, LoanRequest};
mod join_place_state;
mod place_state;
use place_state::PlaceState;

mod borrow_origin;
mod builder_control;
mod builder_lower;
mod builder_patterns;
mod builder_setup;
mod builder_statements;
mod cfg_liveness;
mod cfg_redirect;
mod cfg_successors;
mod cfg_verifier;
mod edge_cleanup;
mod event_use_def;
mod expression_access;
mod expression_eval;
mod graph_instruction;
mod liveness_insert;
mod loan_helpers;
mod pattern_bindings;
mod place_availability;
mod place_prefix;
mod public_lower;
pub(crate) use cfg_verifier::verify;
#[cfg(test)]
pub(crate) use public_lower::lower_function;
pub(crate) use public_lower::lower_function_with_conversions;
mod terminator_targets;
mod transfer_event;

#[cfg(test)]
#[path = "ownership_cfg/tests.rs"]
mod tests;
