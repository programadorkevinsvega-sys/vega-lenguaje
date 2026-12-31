//! Verified type layouts and recursive, target-independent Drop glue.
//!
//! This layer deliberately does not enable a backend. It validates by-value
//! layout recursion and produces an explicit graph of destructor calls that a
//! backend or the execution harness can consume.

#[cfg(test)]
mod c_probe;
#[cfg(test)]
mod c_probe_helpers;
#[cfg(test)]
mod drop_execution;
mod layout_compute_helpers;
mod layout_map_compute;
mod layout_model;
mod layout_named_compute;
mod layout_queries;
mod layout_support;
mod layout_type_compute;
mod layout_verifier;
#[cfg(test)]
mod path_place;
#[cfg(test)]
mod path_transfers;
mod plan_build;
mod plan_builder;
mod plan_model;
mod plan_verifier;
#[cfg(test)]
mod runtime_api;
#[cfg(test)]
mod runtime_model;
mod target_layout_model;
#[cfg(test)]
mod verified_path;

#[cfg(test)]
#[path = "drop_glue/tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) use c_probe::emit_c_drop_glue_probe;
pub(crate) use layout_queries::{
    compute_type_layout, layout_contains_deferred_async, layout_contains_rust_native_abi,
};
pub(crate) use layout_verifier::verify_type_layouts;
#[cfg(test)]
pub(crate) use path_place::drop_path_place_of;
#[cfg(test)]
pub(crate) use path_transfers::{
    drop_path_places_overlap, infer_drop_path_move_destination, put_drop_value_at_path,
    take_drop_value_at_path,
};
#[cfg(test)]
pub(crate) use plan_build::build_module_drop_plans;
pub(crate) use plan_build::{
    build_drop_glue_for_type, build_resource_module_drop_plans, compute_layout_for_ir_type,
    layout_type_from_ir_type, verify_resource_type_layouts,
};
pub(crate) use plan_model::{DropFieldCall, DropGlueBody, DropGluePlan};
#[cfg(test)]
pub(crate) use plan_verifier::verify_drop_glue_plan;
pub(crate) use plan_verifier::verify_drop_glue_plans;
#[cfg(test)]
pub(crate) use runtime_api::{execute_drop_glue, DropPathDestination, DropPathExit, DropPathSlots};
#[cfg(test)]
pub(crate) use runtime_model::{
    AllocationId, ContainerKind, DropRuntime, DropValue, DynamicDropElement, DynamicElementId,
    RuntimeAllocation,
};
#[cfg(test)]
pub(crate) use target_layout_model::ComputedLayoutKind;
pub(crate) use target_layout_model::TargetDataLayout;
#[cfg(test)]
pub(crate) use verified_path::execute_verified_drop_path;
