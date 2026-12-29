fn resolve_function<'a>(
    module: &'a FrontendModule,
    caller: &FrontendFunction,
    call: &FrontendExpression,
) -> Result<(&'a FrontendFunction, Option<ValueId>), String> {
    let FrontendExpressionKind::Call { callee, .. } = &call.kind else {
        return Err(format!("ValueId {} no contiene Call", call.id.0));
    };
    match callee {
        FrontendCallable::Named(name) => {
            let mut matches = module
                .functions
                .iter()
                .filter(|function| function.name == *name);
            let function = matches.next().ok_or_else(|| {
                format!("la llamada '{}' no tiene un cuerpo Vega verificable", name)
            })?;
            if matches.next().is_some() {
                return Err(format!("la llamada '{}' es ambigua", name));
            }
            Ok((function, None))
        }
        FrontendCallable::Method { receiver, name } => {
            let receiver_type = caller
                .expressions
                .get(receiver.0 as usize)
                .filter(|expression| expression.id == *receiver)
                .map(|expression| &expression.ty)
                .ok_or_else(|| format!("receptor ValueId {} inexistente", receiver.0))?;
            let mut candidates = module.functions.iter().filter(|function| {
                function.name.rsplit("::").next() == Some(name.as_str())
                    && function.params.first().is_some_and(|parameter| {
                        local_declaration(function, parameter.local)
                            .is_ok_and(|local| local.name == "self" && &local.ty == receiver_type)
                    })
            });
            let function = candidates.next().ok_or_else(|| {
                format!(
                    "el método '{}::{}' no tiene cuerpo Vega compatible",
                    receiver_type_name(receiver_type),
                    name
                )
            })?;
            if candidates.next().is_some() {
                return Err(format!("el método '{}' es ambiguo", name));
            }
            Ok((function, Some(*receiver)))
        }
        FrontendCallable::Value(value) => Err(format!(
            "la llamada indirecta ValueId {} no tiene identidad ejecutable en el harness",
            value.0
        )),
    }
}

fn receiver_type_name(ty: &Type) -> String {
    match ty {
        Type::Vega { head, .. } => head.clone(),
        Type::Resource(name) => name.clone(),
        Type::String => "String".into(),
        _ => format!("{ty:?}"),
    }
}

fn validate_call_shape(
    caller: &FrontendFunction,
    call: &FrontendExpression,
    callee: &FrontendFunction,
    receiver: Option<ValueId>,
) -> Result<(), String> {
    if callee.is_async {
        return Err(format!(
            "no se puede ejecutar '{}': async/cancelación no está modelado",
            callee.name
        ));
    }
    if !callee.generic_params.is_empty() {
        return Err(format!(
            "no se puede ejecutar '{}': genéricos sin especialización de layouts",
            callee.name
        ));
    }
    if !callee.ownership_checked {
        return Err(format!(
            "callee '{}' no tiene hecho de ownership verificado",
            callee.name
        ));
    }
    let FrontendExpressionKind::Call {
        arguments,
        argument_modes,
        expected_argument_types,
        receiver_mode,
        ..
    } = &call.kind
    else {
        return Err("Invoke no referencia una expresión Call".into());
    };
    if arguments.len() != argument_modes.len() || arguments.len() != expected_argument_types.len() {
        return Err(format!(
            "metadata de argumentos incompleta en ValueId {}",
            call.id.0
        ));
    }

    let offset = usize::from(receiver.is_some());
    if callee.params.len() != arguments.len() + offset {
        return Err(format!(
            "la llamada a '{}' pasa {} parámetros, pero la firma requiere {}",
            callee.name,
            arguments.len() + offset,
            callee.params.len()
        ));
    }

    if let Some(receiver) = receiver {
        let parameter = callee
            .params
            .first()
            .ok_or_else(|| format!("el método '{}' no declara self", callee.name))?;
        let declaration = local_declaration(callee, parameter.local)?;
        let expression = caller
            .expressions
            .get(receiver.0 as usize)
            .filter(|expression| expression.id == receiver)
            .ok_or_else(|| "receptor ausente al validar método".to_string())?;
        if declaration.name != "self"
            || Some(parameter.mode) != *receiver_mode
            || declaration.ty != expression.ty
        {
            return Err(format!(
                "tipo o modo del receptor incompatible en '{}'",
                callee.name
            ));
        }
    } else if receiver_mode.is_some() {
        return Err(format!(
            "la llamada directa a '{}' declara receptor inesperado",
            callee.name
        ));
    }

    for (index, argument) in arguments.iter().enumerate() {
        let parameter = &callee.params[index + offset];
        let declaration = local_declaration(callee, parameter.local)?;
        let expression = caller
            .expressions
            .get(argument.0 as usize)
            .filter(|expression| expression.id == *argument)
            .ok_or_else(|| format!("argumento ValueId {} inexistente", argument.0))?;
        if parameter.mode != argument_modes[index]
            || declaration.ty != expected_argument_types[index]
            || expression.ty != expected_argument_types[index]
        {
            return Err(format!(
                "tipo o modo del argumento {} incompatible con '{}'",
                index, callee.name
            ));
        }
    }
    if call.ty != callee.return_type {
        return Err(format!(
            "tipo de resultado de la llamada a '{}' no coincide con su firma",
            callee.name
        ));
    }
    Ok(())
}

struct PreparedCalleeFrame {
    slots: DropPathSlots,
    owners: BTreeMap<PlacePath, DropOwnerId>,
    receiver_owner: Option<DropOwnerId>,
    receiver_child_owners: DropOwnerPathIds,
    argument_owners: Vec<(usize, DropOwnerId)>,
    argument_child_owners: DropArgumentOwnerPathIds,
}

fn prepare_callee_frame(
    caller: &FrontendFunction,
    call: &FrontendExpression,
    callee: &FrontendFunction,
    receiver: Option<ValueId>,
    mut transfers: PendingCallTransfers,
    state: &mut ExecutionState,
) -> Result<PreparedCalleeFrame, String> {
    validate_call_shape(caller, call, callee, receiver)?;
    let mut slots = empty_frame_slots(callee);
    let mut owners = BTreeMap::new();
    let mut receiver_owner = None;
    let mut receiver_child_owners = Vec::new();
    let mut argument_owners = Vec::new();
    let mut argument_child_owners = Vec::new();
    let offset = usize::from(receiver.is_some());

    for (index, parameter) in callee.params.iter().enumerate() {
        let declaration = local_declaration(callee, parameter.local)?;
        let transfer = if receiver.is_some() && index == 0 {
            transfers.receiver.take()
        } else {
            transfers.arguments.remove(&(index - offset))
        };

        if declaration.ty.is_resource() && parameter.mode != ParamMode::Own {
            return Err(format!(
                "el harness no representa préstamos de recursos entre frames: '{}.{}'",
                callee.name, declaration.name
            ));
        }
        if parameter.mode == ParamMode::Own && declaration.ty.is_resource() {
            let pending = transfer.ok_or_else(|| {
                format!(
                    "falta transferencia own para '{}.{}'",
                    callee.name, declaration.name
                )
            })?;
            let id = pending_root_identity(&pending)?;
            let child_ids = pending_child_identities(&pending);
            install_pending(
                pending,
                &PlacePath::root(parameter.local),
                &mut slots,
                &mut owners,
                state,
            )?;
            if receiver.is_some() && index == 0 {
                receiver_owner = Some(id);
                receiver_child_owners = child_ids;
            } else {
                argument_owners.push((index - offset, id));
                argument_child_owners.push((index - offset, child_ids));
            }
        } else if transfer.is_some() {
            return Err(format!(
                "Move recibido por parámetro no propietario '{}.{}'",
                callee.name, declaration.name
            ));
        }
    }
    if transfers.receiver.is_some() || !transfers.arguments.is_empty() {
        return Err(format!(
            "la llamada a '{}' contiene transferencias own fuera de su firma",
            callee.name
        ));
    }
    Ok(PreparedCalleeFrame {
        slots,
        owners,
        receiver_owner,
        receiver_child_owners,
        argument_owners,
        argument_child_owners,
    })
}

fn finish_frame(
    function: &FrontendFunction,
    exit: DropPathExit,
    mut outgoing: Vec<PendingValue>,
    owners: &BTreeMap<PlacePath, DropOwnerId>,
    pending_local: &[(PlacePath, PendingValue)],
    pending_calls: &BTreeMap<ValueId, PendingCallTransfers>,
) -> Result<FrameOutcome, String> {
    if !pending_local.is_empty() || !pending_calls.is_empty() {
        return Err(format!(
            "la función '{}' termina con transferencias sin consumir",
            function.name
        ));
    }
    if !owners.is_empty() {
        return Err(format!(
            "la función '{}' termina con {} propietarios locales vivos",
            function.name,
            owners.len()
        ));
    }
    let returns_owner = function.return_type.is_resource()
        && matches!(exit, DropPathExit::Return | DropPathExit::Propagate);
    if returns_owner {
        if outgoing.len() != 1 {
            return Err(format!(
                "'{}' debe transferir exactamente un propietario al salir; encontró {}",
                function.name,
                outgoing.len()
            ));
        }
        return Ok(FrameOutcome {
            exit,
            returned: outgoing.pop(),
        });
    }
    if !outgoing.is_empty() {
        return Err(format!(
            "'{}' transfirió un propietario pero su retorno no lo posee",
            function.name
        ));
    }
    Ok(FrameOutcome {
        exit,
        returned: None,
    })
}

