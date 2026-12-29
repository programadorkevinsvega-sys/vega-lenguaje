//! Multi-function ownership/Drop conformance executor.
//!
//! This deterministic harness runs selected paths through verified frontend
//! CFGs. It executes ordered calls, transfers owned values between isolated
//! frames, and preserves owner identity across parameters and return slots.
//! Branch decisions are supplied by tests; this is not a source interpreter,
//! a production runtime, an FFI executor, or a backend.

use std::collections::{BTreeMap, BTreeSet};

use crate::drop_glue::{
    execute_drop_glue, infer_drop_path_move_destination, layout_type_from_ir_type,
    put_drop_value_at_path, take_drop_value_at_path, DropGluePlan, DropPathDestination,
    DropPathExit, DropPathSlots, DropRuntime, DropValue,
};
use crate::ownership_cfg::{
    self, OwnershipEvent, OwnershipInstruction, OwnershipOperation, OwnershipTerminator, PlacePath,
    Projection,
};
use crate::verified_ir::{
    FrontendCallable, FrontendExpression, FrontendExpressionKind, FrontendFunction, FrontendModule,
    LayoutType, LocalId, ParamMode, Type, ValueId,
};

include!("multi_function_drop/state.rs");
include!("multi_function_drop/place_helpers.rs");
include!("multi_function_drop/calls.rs");
include!("multi_function_drop/unwind.rs");
include!("multi_function_drop/execute_frame/setup.rs");
include!("multi_function_drop/execute_frame/selected_path.rs");
include!("multi_function_drop/execute_frame.rs");
include!("multi_function_drop/entry.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drop_glue::{verify_type_layouts, ContainerKind};
    use crate::ownership_cfg::OwnershipCfg;
    use crate::verified_ir::{
        DestructorContract, FrontendAccess, FrontendExpression, FrontendLocal, FrontendParameter,
        FrontendStatement, FrontendStatementKind, FrontendTypeLayout, FrontendTypeLayoutKind,
    };

    include!("multi_function_drop/tests/runtime_support.rs");
    include!("multi_function_drop/tests/owner_tracking.rs");
    include!("multi_function_drop/tests/builders.rs");
    include!("multi_function_drop/tests/calls.rs");
    include!("multi_function_drop/tests/aggregate_calls.rs");
    include!("multi_function_drop/tests/unwind.rs");
    include!("multi_function_drop/tests/rejections.rs");
}
