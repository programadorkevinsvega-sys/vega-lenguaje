fn initial_flow_state(context: &FunctionContext<'_>) -> FlowState {
    let mut locals = vec![LocalState::Uninitialized; context.function.locals.len()];
    for parameter in &context.function.params {
        if let Some(local) = context.function.locals.get(parameter.local.0 as usize) {
            let state = match parameter.mode {
                ParamMode::Read if local.ty.is_resource() => LocalState::BorrowedRead,
                ParamMode::Mut if local.ty.is_resource() => LocalState::BorrowedMut,
                ParamMode::Read | ParamMode::Mut | ParamMode::Own => LocalState::Initialized,
            };
            locals[parameter.local.0 as usize] = state;
        }
    }
    FlowState {
        locals,
        loans: BTreeMap::new(),
        incompatible_loan_merge: false,
    }
}

fn verify_flow(
    context: &FunctionContext<'_>,
    reachable: &BTreeSet<BlockId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let count = context.function.blocks.len();
    let mut inputs: Vec<Option<FlowState>> = vec![None; count];
    let mut outputs: Vec<Option<FlowState>> = vec![None; count];
    inputs[context.function.entry.0 as usize] = Some(initial_flow_state(context));

    let mut changed = true;
    let mut iterations = 0usize;
    let instruction_count = context
        .function
        .blocks
        .iter()
        .map(|block| block.instructions.len())
        .sum::<usize>();
    let iteration_limit = count
        .saturating_add(1)
        .saturating_mul(
            context
                .function
                .locals
                .len()
                .saturating_add(instruction_count)
                .saturating_add(8),
        )
        .saturating_mul(8)
        .max(64);

    while changed && iterations < iteration_limit {
        changed = false;
        iterations += 1;

        for block_id in reachable {
            let index = block_id.0 as usize;
            let Some(input) = inputs[index].clone() else {
                continue;
            };
            let block = &context.function.blocks[index];
            let output = transfer_block(context, block, input);

            if outputs[index].as_ref() != Some(&output) {
                outputs[index] = Some(output.clone());
                changed = true;
            }

            for successor in &context.successors[index] {
                if *successor == context.function.entry {
                    continue;
                }
                let successor_index = successor.0 as usize;
                let merged = match &inputs[successor_index] {
                    Some(previous) => previous.join(&output),
                    None => output.clone(),
                };
                if inputs[successor_index].as_ref() != Some(&merged) {
                    inputs[successor_index] = Some(merged);
                    changed = true;
                }
            }
        }
    }

    if changed {
        diagnostics.push(Diagnostic::function(
            context.function,
            "el análisis de flujo de la IR no alcanzó un punto fijo",
        ));
        return;
    }

    for block_id in reachable {
        let index = block_id.0 as usize;
        let Some(input) = inputs[index].clone() else {
            continue;
        };
        let block = &context.function.blocks[index];
        let output = transfer_block_checked(context, block, input, diagnostics);

        if matches!(
            block.terminator,
            Terminator::Return(_) | Terminator::Unreachable
        ) {
            if !output.loans.is_empty() {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    "la función retorna con préstamos todavía activos",
                ));
            }
            if output.incompatible_loan_merge {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    "el conjunto de préstamos activos difiere entre caminos que se unen",
                ));
            }
            for (index, local) in context.function.locals.iter().enumerate() {
                let local_id = LocalId(index as u32);
                let mode = context.parameter_modes.get(&local_id);
                let owns_local = mode.is_none() || mode == Some(&ParamMode::Own);
                if owns_local && local.ty.is_resource() {
                    match output.locals[index] {
                        LocalState::Initialized => diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            format!(
                                "el recurso '{}' llega al retorno sin MoveOut o Drop",
                                local.name
                            ),
                        )),
                        LocalState::MaybeInitialized => diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            format!(
                                "el recurso '{}' puede llegar vivo al retorno en algún camino",
                                local.name
                            ),
                        )),
                        LocalState::Uninitialized
                        | LocalState::Moved
                        | LocalState::Dropped
                        | LocalState::Unavailable
                        | LocalState::BorrowedRead
                        | LocalState::BorrowedMut => {}
                    }
                }
            }
        }
    }
}

include!("flow_transfer_verifier.rs");


