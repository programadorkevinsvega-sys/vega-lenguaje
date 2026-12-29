//! Target-independent, verified Vega IR v0.
//!
//! This module is deliberately independent from the AST and from every code
//! generator. Frontends lower only after type/contract/ownership analysis;
//! backends accept a Module only after verify() succeeds.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

include!("verified_ir/types_ids.rs");

include!("verified_ir/low_level_models.rs");

include!("verified_ir/frontend_and_flow_models.rs");

include!("verified_ir/low_verifier_models.rs");

include!("verified_ir/verification_entries.rs");

include!("verified_ir/low_verifier_core.rs");

include!("verified_ir/cfg_support.rs");

include!("verified_ir/value_instruction_support.rs");

include!("verified_ir/frontend_verifier.rs");

include!("verified_ir/frontend_statements.rs");

include!("verified_ir/frontend_support_and_binary.rs");

include!("verified_ir/flow_verifier.rs");

include!("verified_ir/scalar_lowering.rs");

#[cfg(test)]
#[path = "verified_ir/tests.rs"]
mod tests;
