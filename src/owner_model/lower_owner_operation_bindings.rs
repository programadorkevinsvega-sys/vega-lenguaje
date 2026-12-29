fn lower_owner_operation_bindings(
    function: &FrontendFunction,
    function_index: u32,
    payloads_emitted: &mut BTreeSet<ValueId>,
    actions: &mut Vec<OwnerAction>,
    operation: &OwnershipOperation,
) -> Result<(), String> {
    match operation {
                    OwnershipOperation::Declare { local, value } => {

                        if is_owned_value(function, *value) {
                            if payloads_emitted.insert(*value) {
                                if is_materialized_expression(function, *value) {
                                    let definition =
                                        value_definition(function, function_index, *value)?;
                                    actions.push(OwnerAction::Materialize {
                                        owner: definition.id,
                                        value: *value,
                                        location: definition.location.clone(),
                                    });
                                }
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    *value,
                                    actions,
                                )?;
                            }
                            actions.push(OwnerAction::Bind {
                                source: location_for_value(function, *value)?,
                                destination: OwnerLocation::Local(*local),
                            });
                        }
            Ok(())
        }
                    OwnershipOperation::AssignLocal { local, value } => {

                        if is_owned_value(function, *value) {
                            if payloads_emitted.insert(*value) {
                                if is_materialized_expression(function, *value) {
                                    let definition =
                                        value_definition(function, function_index, *value)?;
                                    actions.push(OwnerAction::Materialize {
                                        owner: definition.id,
                                        value: *value,
                                        location: definition.location.clone(),
                                    });
                                }
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    *value,
                                    actions,
                                )?;
                            }
                            actions.push(OwnerAction::Replace {
                                source: location_for_value(function, *value)?,
                                destination: OwnerLocation::Local(*local),
                            });
                        }
            Ok(())
        }
                    OwnershipOperation::BindPattern { source, local } => {

                        actions.push(OwnerAction::Bind {
                            source: location_for_place(source),
                            destination: OwnerLocation::Local(*local),
                        });
            Ok(())
        }
                    OwnershipOperation::AssignPlace { target, value } => {

                        match &expr(function, *target)?.kind {
                            FrontendExpressionKind::Index { base, index } => {
                                let container = location_for_value(function, *base)?;
                                if is_owned_value(function, *index) {
                                    if is_materialized_expression(function, *index) {
                                        let definition =
                                            value_definition(function, function_index, *index)?;
                                        actions.push(OwnerAction::Materialize {
                                            owner: definition.id,
                                            value: *index,
                                            location: definition.location.clone(),
                                        });
                                    }
                                    actions.push(OwnerAction::StoreField {
                                        source: location_for_value(function, *index)?,
                                        destination: OwnerLocation::DynamicPayload {
                                            base: Box::new(container.clone()),
                                            operation: *target,
                                            index: 0,
                                        },
                                    });
                                }
                                if is_owned_value(function, *value) {
                                    if is_materialized_expression(function, *value) {
                                        let definition =
                                            value_definition(function, function_index, *value)?;
                                        actions.push(OwnerAction::Materialize {
                                            owner: definition.id,
                                            value: *value,
                                            location: definition.location.clone(),
                                        });
                                    }
                                    actions.push(OwnerAction::StoreField {
                                        source: location_for_value(function, *value)?,
                                        destination: OwnerLocation::DynamicPayload {
                                            base: Box::new(container),
                                            operation: *target,
                                            index: 1,
                                        },
                                    });
                                }
                            }
                            _ if is_owned_value(function, *value) => {
                                let source = location_for_value(function, *value)?;
                                let destination = location_for_value(function, *target)?;
                                if is_materialized_expression(function, *value) {
                                    let definition =
                                        value_definition(function, function_index, *value)?;
                                    actions.push(OwnerAction::Materialize {
                                        owner: definition.id,
                                        value: *value,
                                        location: definition.location.clone(),
                                    });
                                }
                                if matches!(
                                    destination,
                                    OwnerLocation::Field { .. }
                                        | OwnerLocation::VariantField { .. }
                                        | OwnerLocation::GenericPayload { .. }
                                        | OwnerLocation::DynamicPayload { .. }
                                        | OwnerLocation::DynamicIndex { .. }
                                ) {
                                    actions.push(OwnerAction::StoreField {
                                        source,
                                        destination,
                                    });
                                } else {
                                    actions.push(OwnerAction::Bind {
                                        source,
                                        destination,
                                    });
                                }
                            }
                            _ => {}
                        }
            Ok(())
        }
        _ => Ok(()),
    }
}
