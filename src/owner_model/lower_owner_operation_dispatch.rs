use std::collections::BTreeSet;

use super::{lower_owner_operation_bindings, lower_owner_operation_calls, OwnerAction};
use crate::ownership_cfg::OwnershipOperation;
use crate::verified_ir::{FrontendFunction, FrontendTypeLayout, ValueId};

pub(super) struct LowerOwnerOperationContext<'a> {
    pub(super) function: &'a FrontendFunction,
    pub(super) function_index: u32,
    pub(super) layouts: &'a [FrontendTypeLayout],
    pub(super) block: &'a crate::ownership_cfg::OwnershipBlock,
    pub(super) payloads_emitted: &'a mut BTreeSet<ValueId>,
    pub(super) actions: &'a mut Vec<OwnerAction>,
}

pub(super) fn lower_owner_operation_actions(
    context: &mut LowerOwnerOperationContext<'_>,
    operation: &OwnershipOperation,
) -> Result<(), String> {
    match operation {
        OwnershipOperation::Declare { .. }
        | OwnershipOperation::AssignLocal { .. }
        | OwnershipOperation::BindPattern { .. }
        | OwnershipOperation::AssignPlace { .. } => lower_owner_operation_bindings(
            context.function,
            context.function_index,
            context.payloads_emitted,
            context.actions,
            operation,
        ),
        OwnershipOperation::Invoke { .. } | OwnershipOperation::Evaluate(_) => {
            lower_owner_operation_calls(
                context.function,
                context.function_index,
                context.layouts,
                context.block,
                context.payloads_emitted,
                context.actions,
                operation,
            )
        }
    }
}
