//! Concrete specialization of generic frontend functions.
//!
//! The type checker validates generic calls first. This pass then uses those
//! checked argument/return types to clone a template with concrete types,
//! rewrites call targets, and leaves only executable instances for ownership
//! CFG construction and Drop/layout verification.

use std::collections::BTreeMap;

use crate::verified_ir::{FrontendFunction, Type};

mod inference;
mod runtime_instances;
mod specialization;
mod substitution;
mod type_helpers;

#[cfg(test)]
#[path = "monomorphize/tests.rs"]
mod tests;

use inference::infer_substitution;
use substitution::{specialization_name, specialize_template};
use type_helpers::{runtime_concrete_type, stable_fingerprint};

type TypeSubstitutions = BTreeMap<String, Type>;
type ConcreteTypeArguments = Vec<Type>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecializationInfo {
    pub function: String,
    pub type_args: Vec<Type>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecializationOutput {
    pub functions: Vec<FrontendFunction>,
    pub instances: Vec<SpecializationInfo>,
}

pub use runtime_instances::build_runtime_instances;
pub use specialization::specialize_functions_with_metadata;

#[cfg(test)]
use specialization::specialize_functions;
