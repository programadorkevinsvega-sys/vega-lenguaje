fn execute_frame<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    depth: usize,
    mut slots: DropPathSlots,
    mut owners: BTreeMap<PlacePath, DropOwnerId>,
) -> Result<FrameOutcome, String> {
    let (path, cfg, mut pending_local, mut pending_calls, mut outgoing) =
        include!("execute_frame/setup.rs");
    include!("execute_frame/selected_path.rs")
}

