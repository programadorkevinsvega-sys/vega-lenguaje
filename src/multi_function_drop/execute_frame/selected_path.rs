fn execute_selected_path<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    depth: usize,
    mut slots: DropPathSlots,
    mut owners: BTreeMap<PlacePath, DropOwnerId>,
) -> Result<FrameOutcome, String> {
    let path = prepare_selected_path(context, function, depth)?;
    let cfg = &function.ownership_cfg;
    let mut pending_local: Vec<(PlacePath, PendingValue)> = Vec::new();
    let mut pending_calls: BTreeMap<ValueId, PendingCallTransfers> = BTreeMap::new();
    let mut outgoing = Vec::new();

    for (position, block_id) in path.iter().copied().enumerate() {
        let block = cfg
            .blocks
            .get(block_id as usize)
            .filter(|block| block.id == block_id)
            .ok_or_else(|| {
                format!(
                    "la ruta de '{}' referencia el bloque inexistente {}",
                    function.name, block_id
                )
            })?;

        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            match instruction {
                OwnershipInstruction::Event(OwnershipEvent::Move { place }) => {
                    let pending =
                        take_pending(function, place, &mut slots, &mut owners, context.state)?;
                    match infer_drop_path_move_destination(
                        function,
                        block,
                        instruction_index,
                        place,
                    ) {
                        Some(DropPathDestination::Place(destination)) => {
                            if crate::drop_glue::drop_path_places_overlap(place, &destination) {
                                return Err(format!(
                                    "Move solapado en '{}': {:?} -> {:?}",
                                    function.name, place, destination
                                ));
                            }
                            pending_local.push((destination, pending));
                        }
                        Some(DropPathDestination::CallArgument { call, index }) => {
                            let transfer = pending_calls.entry(call).or_default();
                            if transfer.arguments.insert(index, pending).is_some() {
                                return Err(format!(
                                    "argumento own {} duplicado en Invoke ValueId {}",
                                    index, call.0
                                ));
                            }
                        }
                        Some(DropPathDestination::CallReceiver { call }) => {
                            let transfer = pending_calls.entry(call).or_default();
                            if transfer.receiver.replace(pending).is_some() {
                                return Err(format!(
                                    "receptor own duplicado en Invoke ValueId {}",
                                    call.0
                                ));
                            }
                        }
                        Some(DropPathDestination::Return | DropPathDestination::Propagate) => {
                            outgoing.push(pending);
                        }
                        None => {
                            return Err(format!(
                                "Move de {:?} en '{}' no tiene destino verificable",
                                place, function.name
                            ));
                        }
                    }
                }
                OwnershipInstruction::Event(OwnershipEvent::Init { place }) => {
                    if let Some(index) = pending_local
                        .iter()
                        .rposition(|(destination, _)| destination == place)
                    {
                        let (destination, pending) = pending_local.remove(index);
                        install_pending(
                            pending,
                            &destination,
                            &mut slots,
                            &mut owners,
                            context.state,
                        )?;
                    }
                }
                OwnershipInstruction::Event(OwnershipEvent::Drop { place, ty }) => {
                    let slot = slots.get_mut(&place.local).ok_or_else(|| {
                        format!(
                            "falta el slot para Drop LocalId {} en '{}'",
                            place.local.0, function.name
                        )
                    })?;
                    let Some(value) = take_drop_value_at_path(slot, &place.projections)? else {
                        if owners
                            .keys()
                            .any(|owner_place| place_is_within(owner_place, place))
                        {
                            return Err(format!(
                                "Drop condicional de {:?} dejó identidades de propietario huérfanas",
                                place
                            ));
                        }
                        continue;
                    };

                    context.state.mark_destroyed(place, &mut owners)?;
                    execute_typed_drop(context, ty, value)?;
                }
                OwnershipInstruction::Event(_) => {}
                // El Move + Init anteriores preparan el slot; BindPattern
                // documenta la transferencia que el executor ya registró.
                OwnershipInstruction::Operation(OwnershipOperation::BindPattern { .. }) => {}
                OwnershipInstruction::Operation(OwnershipOperation::Invoke { call }) => {
                    let expression = function
                        .expressions
                        .get(call.0 as usize)
                        .filter(|expression| expression.id == *call)
                        .ok_or_else(|| {
                            format!("Invoke ValueId {} no existe en '{}'", call.0, function.name)
                        })?;
                    let (callee, receiver) =
                        resolve_function(context.module, function, expression)?;
                    let transfers = pending_calls.remove(call).unwrap_or_default();
                    let prepared = prepare_callee_frame(
                        function,
                        expression,
                        callee,
                        receiver,
                        transfers,
                        context.state,
                    )?;
                    let PreparedCalleeFrame {
                        slots: callee_slots,
                        owners: callee_owners,
                        receiver_owner,
                        receiver_child_owners,
                        argument_owners,
                        argument_child_owners,
                    } = prepared;

                    let trace_index = context.state.calls.len();
                    context.state.calls.push(DropCallTrace {
                        caller: function.name.clone(),
                        call: *call,
                        callee: callee.name.clone(),
                        receiver_owner,
                        receiver_child_owners,
                        argument_owners,
                        argument_child_owners,
                        returned_owner: None,
                        returned_child_owners: Vec::new(),
                    });

                    let outcome =
                        execute_frame(context, callee, depth + 1, callee_slots, callee_owners)?;
                    if outcome.exit == DropPathExit::Unreachable {
                        unwind_frame(
                            context,
                            function,
                            &mut slots,
                            &mut owners,
                            &mut pending_local,
                            &mut pending_calls,
                            &outgoing,
                        )?;
                        return Ok(FrameOutcome {
                            exit: DropPathExit::Unreachable,
                            returned: None,
                        });
                    }

                    let call_returns_owner = expression.ty.is_resource();
                    if outcome.returned.is_some() != call_returns_owner {
                        return Err(format!(
                            "el resultado de '{}' no coincide con el ownership de la expresión de llamada",
                            callee.name
                        ));
                    }
                    if let Some(returned) = outcome.returned {
                        let id = pending_root_identity(&returned)?;
                        let child_ids = pending_child_identities(&returned);
                        let temporary = function.temporary_values.iter()
                            .find(|(value, _)| *value == *call)
                            .map(|(_, local)| *local)
                            .ok_or_else(|| format!(
                                "la llamada propietaria ValueId {} no tiene slot temporal de resultado",
                                call.0
                            ))?;
                        let destination = PlacePath::root(temporary);
                        let declaration = local_declaration(function, temporary)?;
                        if !declaration.ty.is_resource() || declaration.ty != expression.ty {
                            return Err(format!(
                                "el slot temporal de ValueId {} no conserva el tipo propietario del resultado",
                                call.0
                            ));
                        }
                        install_pending(
                            returned,
                            &destination,
                            &mut slots,
                            &mut owners,
                            context.state,
                        )?;
                        context.state.calls[trace_index].returned_owner = Some(id);
                        context.state.calls[trace_index].returned_child_owners = child_ids;
                    }
                }
                OwnershipInstruction::Operation(
                    OwnershipOperation::Declare { .. }
                    | OwnershipOperation::AssignLocal { .. }
                    | OwnershipOperation::AssignPlace { .. }
                    | OwnershipOperation::Evaluate(_),
                ) => {}
            }
        }

        let terminal = match &block.terminator {
            OwnershipTerminator::Return(_) => Some(DropPathExit::Return),
            OwnershipTerminator::Propagate { .. } => Some(DropPathExit::Propagate),
            OwnershipTerminator::Unreachable => Some(DropPathExit::Unreachable),
            _ => None,
        };
        if let Some(exit) = terminal {
            if position + 1 != path.len() {
                return Err(format!(
                    "la ruta de '{}' continúa después del terminador del bloque {}",
                    function.name, block_id
                ));
            }
            if exit == DropPathExit::Unreachable {
                unwind_frame(
                    context,
                    function,
                    &mut slots,
                    &mut owners,
                    &mut pending_local,
                    &mut pending_calls,
                    &outgoing,
                )?;
            }
            return finish_frame(
                function,
                exit,
                outgoing,
                &owners,
                &pending_local,
                &pending_calls,
            );
        }

        let next = path.get(position + 1).copied().ok_or_else(|| {
            format!(
                "la ruta de '{}' termina antes del terminador del bloque {}",
                function.name, block_id
            )
        })?;
        let valid_edge = match &block.terminator {
            OwnershipTerminator::Jump(target) => *target == next,
            OwnershipTerminator::Branch {
                then_block,
                else_block,
                ..
            } => *then_block == next || *else_block == next,
            OwnershipTerminator::Match {
                arms, otherwise, ..
            } => *otherwise == next || arms.iter().any(|(_, target)| *target == next),
            OwnershipTerminator::ForNext { body, exit, .. } => *body == next || *exit == next,
            OwnershipTerminator::Try { success, error, .. } => *success == next || *error == next,
            OwnershipTerminator::Return(_)
            | OwnershipTerminator::Propagate { .. }
            | OwnershipTerminator::Unreachable => false,
        };
        if !valid_edge {
            return Err(format!(
                "arista {} -> {} no corresponde al terminador de '{}'",
                block_id, next, function.name
            ));
        }
    }

    Err(format!(
        "la ruta de '{}' no alcanzó un terminador",
        function.name
    ))
}