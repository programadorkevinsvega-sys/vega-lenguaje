mod invoke;
mod selected_path;
mod setup;

use super::state::{DropOwnerId, ExecutionContext, FrameOutcome};
use crate::drop_glue::{DropPathSlots, DropRuntime};
use crate::ownership_cfg::PlacePath;
use crate::verified_ir::FrontendFunction;
use selected_path::execute_selected_path;
use std::collections::BTreeMap;

pub(in crate::multi_function_drop) fn execute_frame<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    depth: usize,
    slots: DropPathSlots,
    owners: BTreeMap<PlacePath, DropOwnerId>,
) -> Result<FrameOutcome, String> {
    execute_selected_path(context, function, depth, slots, owners)
}
