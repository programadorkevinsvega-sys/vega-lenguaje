pub(crate) mod layout_compute_helpers;
pub(crate) mod layout_map_compute;
pub(crate) mod layout_model;
pub(crate) mod layout_named_compute;
pub(crate) mod layout_queries;
pub(crate) mod layout_support;
pub(crate) mod layout_type_compute;
pub(crate) mod layout_verifier;
pub(crate) mod target_layout_model;
mod type_conversion;

pub(crate) use layout_verifier::verify_type_layouts;
pub(crate) use type_conversion::layout_type_from_ir_type;
