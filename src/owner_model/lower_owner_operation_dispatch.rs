struct LowerOwnerOperationContext<'a> {
    function: &'a FrontendFunction,
    function_index: u32,
    layouts: &'a [FrontendTypeLayout],
    block: &'a crate::ownership_cfg::OwnershipBlock,
    payloads_emitted: &'a mut BTreeSet<ValueId>,
    actions: &'a mut Vec<OwnerAction>,
}

fn lower_owner_operation_actions(
    context: &mut LowerOwnerOperationContext<'_>,
    operation: &OwnershipOperation,
) -> Result<(), String> {
    match operation {
        OwnershipOperation::Declare { .. }
        | OwnershipOperation::AssignLocal { .. }
        | OwnershipOperation::BindPattern { .. }
        | OwnershipOperation::AssignPlace { .. } =>
            lower_owner_operation_bindings(
                context.function,
                context.function_index,
                context.payloads_emitted,
                context.actions,
                operation,
            ),
        OwnershipOperation::Invoke { .. }
        | OwnershipOperation::Evaluate(_) =>
            lower_owner_operation_calls(
                context.function,
                context.function_index,
                context.layouts,
                context.block,
                context.payloads_emitted,
                context.actions,
                operation,
            ),
    }
}
