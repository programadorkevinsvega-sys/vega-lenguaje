struct LowerOwnerEventContext<'a> {
    function: &'a FrontendFunction,
    function_index: u32,
    layouts: &'a [FrontendTypeLayout],
    block: &'a crate::ownership_cfg::OwnershipBlock,
    instruction_index: usize,
    init_owners: &'a BTreeMap<(u32, usize), OwnerId>,
    tracked_locations: &'a BTreeSet<OwnerLocation>,
    tracked_loans: &'a BTreeSet<LoanId>,
    deferred_transfer_locations: &'a BTreeSet<OwnerLocation>,
    payloads_emitted: &'a mut BTreeSet<ValueId>,
    actions: &'a mut Vec<OwnerAction>,
    definitions: &'a [OwnerDefinition],
}

fn lower_owner_event_actions(
    context: &mut LowerOwnerEventContext<'_>,
    event: &OwnershipEvent,
) -> Result<(), String> {
    let function = context.function;
    let function_index = context.function_index;
    let layouts = context.layouts;
    let block = context.block;
    let instruction_index = context.instruction_index;
    let init_owners = context.init_owners;
    let tracked_locations = context.tracked_locations;
    let tracked_loans = context.tracked_loans;
    let deferred_transfer_locations = context.deferred_transfer_locations;
    let payloads_emitted = &mut *context.payloads_emitted;
    let actions = &mut *context.actions;
    let definitions = context.definitions;
    match event {

                    OwnershipEvent::Read { place }
                        if tracked_locations.contains(&location_for_place(place)) =>
                    {
                        actions.push(OwnerAction::Read {
                            place: place.clone(),
                        })
                    }
                    OwnershipEvent::Read { .. } => {}
                    OwnershipEvent::Move { place }
                        if tracked_locations.contains(&location_for_place(place))
                            && !matches!(&block.terminator, OwnershipTerminator::Try { operand, .. }
                            if location_for_value(function, *operand).ok().as_ref() == Some(&location_for_place(place))) =>
                    {
                        let location = location_for_place(place);
                        if let Some(value) = definitions.iter().find_map(|definition| {
                            let OwnerOrigin::SsaValue { value } = &definition.origin else {
                                return None;
                            };
                            let value = *value;
                            if definition.location != location || payloads_emitted.contains(&value)
                            {
                                return None;
                            }
                            is_materialized_expression(function, value).then_some(value)
                        }) {
                            payloads_emitted.insert(value);
                            let definition = value_definition(function, function_index, value)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id,
                                value,
                                location: definition.location.clone(),
                            });
                            append_aggregate_payload_actions(
                                function,
                                function_index,
                                value,
                                actions,
                            )?;
                        }
                        actions.push(OwnerAction::Move {
                            place: place.clone(),
                        });
                        match &block.terminator {
                            OwnershipTerminator::Return(Some(value))
                                if location_for_value(function, *value).ok().as_ref()
                                    == Some(&location) =>
                            {
                                actions.push(OwnerAction::Return {
                                    source: location.clone(),
                                    value: *value,
                                });
                            }
                            OwnershipTerminator::Propagate { operand, .. }
                                if location_for_value(function, *operand).ok().as_ref()
                                    == Some(&location) =>
                            {
                                actions.push(OwnerAction::Propagate {
                                    source: location.clone(),
                                    operand: *operand,
                                });
                            }
                            _ => {}
                        }
                    }
                    OwnershipEvent::BorrowShared { loan, origin, .. }
                        if tracked_loans.contains(loan) =>
                    {
                        let location = location_for_place(origin);
                        if let Some(value) = definitions.iter().find_map(|definition| {
                            let OwnerOrigin::SsaValue { value } = &definition.origin else {
                                return None;
                            };
                            let value = *value;
                            (definition.location == location
                                && matches!(
                                    expr(function, value).ok()?.kind,
                                    FrontendExpressionKind::List(_)
                                        | FrontendExpressionKind::Map(_)
                                ))
                            .then_some(value)
                        }) {
                            if payloads_emitted.insert(value) {
                                let definition = value_definition(function, function_index, value)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value,
                                    location: definition.location.clone(),
                                });
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    value,
                                    actions,
                                )?;
                            }
                        }
                        actions.push(OwnerAction::Borrow {
                            place: origin.clone(),
                            loan: *loan,
                            mutable: false,
                        });
                    }
                    OwnershipEvent::BorrowMut { loan, origin, .. }
                        if tracked_loans.contains(loan) =>
                    {
                        let location = location_for_place(origin);
                        if let Some(value) = definitions.iter().find_map(|definition| {
                            let OwnerOrigin::SsaValue { value } = &definition.origin else {
                                return None;
                            };
                            let value = *value;
                            (definition.location == location
                                && matches!(
                                    expr(function, value).ok()?.kind,
                                    FrontendExpressionKind::List(_)
                                        | FrontendExpressionKind::Map(_)
                                ))
                            .then_some(value)
                        }) {
                            if payloads_emitted.insert(value) {
                                let definition = value_definition(function, function_index, value)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value,
                                    location: definition.location.clone(),
                                });
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    value,
                                    actions,
                                )?;
                            }
                        }
                        actions.push(OwnerAction::Borrow {
                            place: origin.clone(),
                            loan: *loan,
                            mutable: true,
                        });
                    }
                    OwnershipEvent::EndBorrow { loan } if tracked_loans.contains(loan) => actions
                        .push(OwnerAction::EndBorrow {
                            loan: *loan,
                            conditional: false,
                        }),
                    OwnershipEvent::EndBorrowIfActive { loan } if tracked_loans.contains(loan) => {
                        actions.push(OwnerAction::EndBorrow {
                            loan: *loan,
                            conditional: true,
                        })
                    }
                    OwnershipEvent::Drop { place, .. }
                        if tracked_locations.contains(&location_for_place(place))
                            && !deferred_transfer_locations
                                .contains(&location_for_place(place))
                            && !matches!(&block.terminator, OwnershipTerminator::Try { operand, .. }
                            if location_for_value(function, *operand).ok().as_ref() == Some(&location_for_place(place))) =>
                    {
                        actions.push(OwnerAction::Drop {
                            place: place.clone(),
                            conditional: true,
                        })
                    }
                    OwnershipEvent::BorrowShared { .. }
                    | OwnershipEvent::BorrowMut { .. }
                    | OwnershipEvent::EndBorrow { .. }
                    | OwnershipEvent::EndBorrowIfActive { .. }
                    | OwnershipEvent::Drop { .. }
                    | OwnershipEvent::Move { .. } => {}
                    OwnershipEvent::AssumeVariant { place, variant } => {
                        let payloads = variant_payload_types(function, layouts, place, variant)?;
                        if !payloads.is_empty()
                            && tracked_locations.contains(&location_for_place(place))
                        {
                            actions.push(OwnerAction::AssumeVariant {
                                place: place.clone(),
                                variant: variant.clone(),
                                payloads,
                            });
                        }
                    }
                    OwnershipEvent::Init { place } => {
                        if let Some(owner) = init_owners.get(&(block.id, instruction_index)) {
                            actions.push(OwnerAction::Init {
                                place: place.clone(),
                                owner: *owner,
                            });
                        }
                    }
                    }
    Ok(())
}
