use super::path_place::drop_path_place_of;
use super::runtime_api::DropPathDestination;
use super::runtime_model::DropValue;
use crate::frontend_model::FrontendFunction;
fn infer_call_transfer_destination(
    function: &FrontendFunction,
    call: crate::frontend_model::ValueId,
    source: &crate::ownership_cfg::PlacePath,
) -> Option<DropPathDestination> {
    use crate::frontend_model::{FrontendCallable, FrontendExpressionKind, ParamMode};

    let expression = function
        .expressions
        .get(call.0 as usize)
        .filter(|expression| expression.id == call)?;
    let FrontendExpressionKind::Call {
        callee,
        arguments,
        argument_modes,
        receiver_mode,
        ..
    } = &expression.kind
    else {
        return None;
    };

    for (index, argument) in arguments.iter().enumerate() {
        if argument_modes.get(index) == Some(&ParamMode::Own)
            && drop_path_place_of(function, *argument).as_ref() == Some(source)
        {
            return Some(DropPathDestination::CallArgument { call, index });
        }
    }

    if *receiver_mode == Some(ParamMode::Own) {
        if let FrontendCallable::Method { receiver, .. } = callee {
            if drop_path_place_of(function, *receiver).as_ref() == Some(source) {
                return Some(DropPathDestination::CallReceiver { call });
            }
        }
    }
    None
}

pub(crate) fn infer_drop_path_move_destination(
    function: &FrontendFunction,
    block: &crate::ownership_cfg::OwnershipBlock,
    instruction_index: usize,
    source: &crate::ownership_cfg::PlacePath,
) -> Option<DropPathDestination> {
    use crate::ownership_cfg::{
        OwnershipInstruction, OwnershipOperation, OwnershipTerminator, PlacePath,
    };

    for instruction in block.instructions.iter().skip(instruction_index + 1) {
        let OwnershipInstruction::Operation(operation) = instruction else {
            continue;
        };
        if let OwnershipOperation::BindPattern {
            source: bound_source,
            local,
        } = operation
        {
            if bound_source == source {
                return Some(DropPathDestination::Place(PlacePath::root(*local)));
            }
            continue;
        }
        let (value, direct_destination) = match operation {
            OwnershipOperation::Declare { local, value }
            | OwnershipOperation::AssignLocal { local, value } => {
                (*value, Some(PlacePath::root(*local)))
            }
            OwnershipOperation::AssignPlace { target, value } => {
                (*value, drop_path_place_of(function, *target))
            }
            OwnershipOperation::Invoke { call } => (*call, None),
            OwnershipOperation::Evaluate(value) => (*value, None),
            OwnershipOperation::BindPattern { .. } => continue,
        };

        if let Some(destination) = infer_call_transfer_destination(function, value, source) {
            return Some(destination);
        }
        if drop_path_place_of(function, value).as_ref() == Some(source) {
            return direct_destination.map(DropPathDestination::Place);
        }
    }

    if let OwnershipTerminator::Return(Some(value)) = &block.terminator {
        if let Some(destination) = infer_call_transfer_destination(function, *value, source) {
            return Some(destination);
        }
        let return_place = drop_path_place_of(function, *value).or_else(|| {
            function
                .temporary_values
                .iter()
                .find(|(temporary_value, _)| temporary_value == value)
                .map(|(_, local)| PlacePath::root(*local))
        });
        if return_place.as_ref() == Some(source) {
            return Some(DropPathDestination::Return);
        }
    }
    if let OwnershipTerminator::Propagate { operand, .. } = &block.terminator {
        let operand_place = drop_path_place_of(function, *operand).or_else(|| {
            function
                .temporary_values
                .iter()
                .find(|(temporary_value, _)| temporary_value == operand)
                .map(|(_, local)| PlacePath::root(*local))
        });
        if operand_place.as_ref() == Some(source) {
            return Some(DropPathDestination::Propagate);
        }
    }

    // Pattern bindings and assignments to projections encode their destination
    // directly as Init(place), without necessarily emitting a binding Operation.
    for instruction in block.instructions.iter().skip(instruction_index + 1) {
        match instruction {
            OwnershipInstruction::Event(crate::ownership_cfg::OwnershipEvent::Init { place }) => {
                return Some(DropPathDestination::Place(place.clone()))
            }
            OwnershipInstruction::Operation(_) => break,
            OwnershipInstruction::Event(crate::ownership_cfg::OwnershipEvent::Move { .. }) => break,
            _ => {}
        }
    }
    None
}

pub(crate) fn drop_path_places_overlap(
    left: &crate::ownership_cfg::PlacePath,
    right: &crate::ownership_cfg::PlacePath,
) -> bool {
    if left.local != right.local {
        return false;
    }
    left.projections
        .iter()
        .zip(&right.projections)
        .all(|(a, b)| a == b)
}

pub(crate) fn put_drop_value_at_path(
    root: &mut Option<DropValue>,
    projections: &[crate::ownership_cfg::Projection],
    value: DropValue,
) -> Result<(), String> {
    use crate::ownership_cfg::Projection;

    fn put_nested(
        current: &mut DropValue,
        projections: &[Projection],
        value: DropValue,
    ) -> Result<(), String> {
        let Some((projection, rest)) = projections.split_first() else {
            return Err("el destino Move debe identificar un campo concreto".into());
        };
        let slot = match projection {
            Projection::Field(name) => {
                let DropValue::Struct(fields) = current else {
                    return Err(format!(
                        "destino Field('{name}') sobre un valor que no es Struct"
                    ));
                };
                fields.get_mut(name).ok_or_else(|| {
                    format!("destino Move: campo '{name}' inexistente en el valor")
                })?
            }
            Projection::VariantField { variant, index } => {
                let DropValue::Enum {
                    variant: active,
                    fields,
                } = current
                else {
                    return Err(format!(
                        "destino de variante '{variant}' sobre un valor que no es Enum"
                    ));
                };
                if active != variant {
                    return Err(format!(
                        "destino Move requiere variante '{variant}', pero está activa '{active}'"
                    ));
                }
                fields.get_mut(*index as usize).ok_or_else(|| {
                    format!("destino Move: campo {index} inexistente en variante '{variant}'")
                })?
            }
            Projection::DynamicIndex => {
                return Err(
                    "el harness Drop no puede instalar un índice dinámico sin índice concreto"
                        .into(),
                )
            }
        };

        if rest.is_empty() {
            if slot.is_some() {
                return Err(
                    "Move intentó sobrescribir un destino que todavía conserva un propietario"
                        .into(),
                );
            }
            *slot = Some(Box::new(value));
            Ok(())
        } else {
            let child = slot.as_deref_mut().ok_or_else(|| {
                "Move intentó instalar un campo dentro de un destino no inicializado".to_string()
            })?;
            put_nested(child, rest, value)
        }
    }

    if projections.is_empty() {
        if root.is_some() {
            return Err(
                "Move intentó sobrescribir un titular que todavía conserva un propietario".into(),
            );
        }
        *root = Some(value);
        return Ok(());
    }
    let current = root.as_mut().ok_or_else(|| {
        "Move intentó instalar un campo dentro de un titular no inicializado".to_string()
    })?;
    put_nested(current, projections, value)
}

pub(crate) fn take_drop_value_at_path(
    root: &mut Option<DropValue>,
    projections: &[crate::ownership_cfg::Projection],
) -> Result<Option<DropValue>, String> {
    use crate::ownership_cfg::Projection;

    fn take_nested(
        current: &mut DropValue,
        projections: &[Projection],
    ) -> Result<Option<DropValue>, String> {
        let Some((projection, rest)) = projections.split_first() else {
            return Err("una proyección Drop debe identificar un campo concreto".into());
        };
        match projection {
            Projection::Field(name) => {
                let DropValue::Struct(fields) = current else {
                    return Err(format!(
                        "proyección Field('{name}') sobre un valor que no es Struct"
                    ));
                };
                let slot = fields
                    .get_mut(name)
                    .ok_or_else(|| format!("Drop path: campo '{name}' inexistente en el valor"))?;
                if rest.is_empty() {
                    Ok(slot.take().map(|value| *value))
                } else {
                    match slot.as_deref_mut() {
                        Some(child) => take_nested(child, rest),
                        None => Ok(None),
                    }
                }
            }
            Projection::VariantField { variant, index } => {
                let DropValue::Enum {
                    variant: active,
                    fields,
                } = current
                else {
                    return Err(format!(
                        "proyección de variante '{variant}' sobre un valor que no es Enum"
                    ));
                };
                if active != variant {
                    return Ok(None);
                }
                let slot = fields.get_mut(*index as usize).ok_or_else(|| {
                    format!("Drop path: campo {index} inexistente en variante '{variant}'")
                })?;
                if rest.is_empty() {
                    Ok(slot.take().map(|value| *value))
                } else {
                    match slot.as_deref_mut() {
                        Some(child) => take_nested(child, rest),
                        None => Ok(None),
                    }
                }
            }
            Projection::DynamicIndex => Err(
                "el harness Drop no puede ejecutar un índice dinámico sin índice concreto".into(),
            ),
        }
    }

    if projections.is_empty() {
        return Ok(root.take());
    }
    match root.as_mut() {
        Some(value) => take_nested(value, projections),
        None => Ok(None),
    }
}
