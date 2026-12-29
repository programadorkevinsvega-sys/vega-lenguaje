fn lower_owner_operation_calls(
    function: &FrontendFunction,
    function_index: u32,
    layouts: &[FrontendTypeLayout],
    block: &crate::ownership_cfg::OwnershipBlock,
    payloads_emitted: &mut BTreeSet<ValueId>,
    actions: &mut Vec<OwnerAction>,
    operation: &OwnershipOperation,
) -> Result<(), String> {
    match operation {
                    OwnershipOperation::Invoke { call } => {

                        let call_expr = expr(function, *call)?;
                        if let FrontendExpressionKind::Call {
                            callee,
                            arguments,
                            argument_modes,
                            expected_argument_types,
                            receiver_mode,
                            ..
                        } = &call_expr.kind
                        {
                            let name = callee_name(function, callee)?;
                            let wrapper_variant = match callee {
                                FrontendCallable::Named(name) if matches!(name.as_str(), "Some" | "Ok" | "Err") => Some(name.clone()),
                                FrontendCallable::Named(name) if layouts.iter().any(|layout| {
                                    layout.name == type_head(&call_expr.ty).unwrap_or("")
                                        && matches!(&layout.kind, FrontendTypeLayoutKind::Enum { variants }
                                            if variants.iter().any(|variant| variant.name == *name))
                                }) => Some(name.clone()),
                                _ => None,
                            };
                            let constructor = matches!(callee, FrontendCallable::Named(name) if name.chars().next().is_some_and(char::is_uppercase))
                                && wrapper_variant.is_none();
                            // Toda llamada que devuelve un recurso crea un propietario
                            // SSA, no solo los constructores y wrappers. Esto cubre
                            // retornos externos usados inmediatamente como payload de Ok/Some.
                            if call_expr.ty.is_resource() {
                                let definition = value_definition(function, function_index, *call)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value: *call,
                                    location: definition.location.clone(),
                                });
                            }
                            for (index, argument) in arguments.iter().enumerate() {
                                if argument_modes.get(index) == Some(&ParamMode::Own)
                                    && is_owned_value(function, *argument)
                                {
                                    let source = location_for_consumed_value(function, *argument)?;
                                    if let Some(variant) = &wrapper_variant {
                                        actions.push(OwnerAction::Wrap {
                                            source: location_for_consumed_value(
                                                function, *argument,
                                            )?,
                                            wrapper: *call,
                                            variant: variant.clone(),
                                            field_index: checked_index(index, "campo de variante")?,
                                        });
                                    } else if constructor {
                                        let field_name = layouts.iter().find(|layout| layout.name == type_head(&call_expr.ty).unwrap_or(""))
                                            .and_then(|layout| match &layout.kind {
                                                FrontendTypeLayoutKind::Struct { fields } => fields.get(index).map(|field| field.name.clone()),
                                                _ => None,
                                            })
                                            .ok_or_else(|| format!("constructor propietario {} sin campo/layout verificable para argumento {index}", name))?;
                                        actions.push(OwnerAction::StoreField {
                                            source,
                                            destination: OwnerLocation::Field {
                                                base: Box::new(location_for_value(
                                                    function, *call,
                                                )?),
                                                name: field_name,
                                            },
                                        });
                                    } else if let FrontendCallable::Method { receiver, .. } = callee
                                    {
                                        let receiver_head =
                                            type_head(&expr(function, *receiver)?.ty);
                                        if matches!(receiver_head, Some("List" | "Map")) {
                                            actions.push(OwnerAction::StoreField {
                                                source,
                                                destination: OwnerLocation::DynamicPayload {
                                                    base: Box::new(location_for_value(
                                                        function, *receiver,
                                                    )?),
                                                    operation: *call,
                                                    index: checked_index(
                                                        index,
                                                        "argumento de colección",
                                                    )?,
                                                },
                                            });
                                        } else {
                                            actions.push(OwnerAction::TransferCall {
                                                source,
                                                call: *call,
                                                callee: name.clone(),
                                                parameter_index: Some(checked_index(
                                                    index,
                                                    "parámetro de llamada",
                                                )?),
                                                argument_type: expected_argument_types
                                                    .get(index)
                                                    .cloned()
                                                    .unwrap_or(
                                                        expr(function, *argument)?.ty.clone(),
                                                    ),
                                            });
                                        }
                                    } else {
                                        actions.push(OwnerAction::TransferCall {
                                            source,
                                            call: *call,
                                            callee: name.clone(),
                                            parameter_index: Some(checked_index(
                                                index,
                                                "parámetro de llamada",
                                            )?),
                                            argument_type: expected_argument_types
                                                .get(index)
                                                .cloned()
                                                .unwrap_or(expr(function, *argument)?.ty.clone()),
                                        });
                                    }
                                }
                            }
                            if let (
                                FrontendCallable::Method { receiver, .. },
                                Some(ParamMode::Own),
                            ) = (callee, receiver_mode)
                            {
                                if is_owned_value(function, *receiver)
                                    && !matches!(
                                        type_head(&expr(function, *receiver)?.ty),
                                        Some("List" | "Map")
                                    )
                                {
                                    actions.push(OwnerAction::TransferCall {
                                        source: location_for_consumed_value(function, *receiver)?,
                                        call: *call,
                                        callee: name.clone(),
                                        parameter_index: None,
                                        argument_type: expr(function, *receiver)?.ty.clone(),
                                    });
                                }
                            }
                        }
                        if call_expr.ty.is_resource() {
                            let definition = value_definition(function, function_index, *call)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id,
                                value: *call,
                                location: definition.location.clone(),
                            });
                        }
            Ok(())
        }
                    OwnershipOperation::Evaluate(value) => {

                        if is_owned_value(function, *value)
                            && is_materialized_expression(function, *value)
                        {
                            if payloads_emitted.insert(*value) {
                                let definition =
                                    value_definition(function, function_index, *value)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value: *value,
                                    location: definition.location.clone(),
                                });
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    *value,
                                    actions,
                                )?;
                            }
                            let location = location_for_value(function, *value)?;
                            let has_cfg_drop = block.instructions.iter().any(|candidate| {
                                matches!(candidate, OwnershipInstruction::Event(OwnershipEvent::Drop { place, .. })
                                    if location_for_place(place) == location)
                            });
                            let is_try_operand = matches!(
                                &block.terminator,
                                OwnershipTerminator::Try { operand, .. }
                                    if location_for_value(function, *operand).ok().as_ref() == Some(&location)
                            );
                            if !has_cfg_drop && !is_try_operand {
                                actions.push(OwnerAction::DropLocation {
                                    location,
                                    conditional: false,
                                });
                            }
                        }
            Ok(())
        }
        _ => Ok(()),
    }
}
