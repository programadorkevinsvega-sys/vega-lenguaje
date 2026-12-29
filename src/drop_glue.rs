//! Verified type layouts and recursive, target-independent Drop glue.
//!
//! This layer deliberately does not enable a backend. It validates by-value
//! layout recursion and produces an explicit graph of destructor calls that a
//! backend or the execution harness can consume.

use std::collections::{BTreeMap, BTreeSet};

#[path = "drop_glue/verified_path.rs"]
mod verified_path;
pub(crate) use verified_path::drop_path_place_of;
pub use verified_path::execute_verified_drop_path;

#[path = "drop_glue/layout_verifier.rs"]
mod layout_verifier;
pub use layout_verifier::verify_type_layouts;

use crate::verified_ir::{
    DestructorContract, FrontendFunction, FrontendModule, FrontendTypeLayout,
    FrontendTypeLayoutKind, LayoutField, LayoutType, LocalId,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedTypeLayouts {
    layouts: BTreeMap<String, FrontendTypeLayout>,
}

impl VerifiedTypeLayouts {
    pub fn get(&self, name: &str) -> Option<&FrontendTypeLayout> {
        self.layouts.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &FrontendTypeLayout)> {
        self.layouts.iter()
    }
}

include!("drop_glue/layout_support.rs");

include!("drop_glue/target_layout_model.rs");

include!("drop_glue/layout_queries.rs");

include!("drop_glue/layout_compute_helpers.rs");

include!("drop_glue/layout_type_compute.rs");
include!("drop_glue/layout_named_compute.rs");
include!("drop_glue/layout_map_compute.rs");

include!("drop_glue/plan_model.rs");

include!("drop_glue/plan_build.rs");

include!("drop_glue/plan_builder.rs");

include!("drop_glue/c_probe_helpers.rs");
include!("drop_glue/c_probe.rs");

include!("drop_glue/runtime_model.rs");

include!("drop_glue/runtime_api.rs");

include!("drop_glue/path_transfers.rs");

include!("drop_glue/drop_execution.rs");

#[cfg(test)]
#[path = "drop_glue/tests.rs"]
mod tests;
