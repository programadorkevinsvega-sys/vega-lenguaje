fn execute_frame<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    depth: usize,
    slots: DropPathSlots,
    owners: BTreeMap<PlacePath, DropOwnerId>,
) -> Result<FrameOutcome, String> {
    execute_selected_path(context, function, depth, slots, owners)
}

