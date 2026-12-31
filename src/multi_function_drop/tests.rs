use super::state::ExecutionState;
use super::{DropOwnerId, DropProgramPaths};
use crate::drop_glue::{verify_type_layouts, ContainerKind, DropGluePlan, DropRuntime, DropValue};
use crate::ownership_cfg::{PlacePath, Projection};
use crate::verified_ir::{
    DestructorContract, FrontendAccess, FrontendExpression, FrontendExpressionKind,
    FrontendFunction, FrontendLocal, FrontendModule, FrontendParameter, FrontendStatement,
    FrontendStatementKind, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutType, LocalId,
    ParamMode, Type, ValueId,
};

mod aggregate_calls;
mod builders;
mod calls;
mod owner_tracking;
mod rejections;
mod returned_values;
mod runtime_support;
mod unwind;

pub(super) use builders::{
    function, local, local_owner_expression, lower_all, module, selected_paths,
};
pub(super) use runtime_support::{token_layout, token_plan, CountingRuntime};
