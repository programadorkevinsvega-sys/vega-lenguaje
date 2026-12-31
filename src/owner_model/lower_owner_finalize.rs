use std::collections::BTreeSet;

use super::{
    expr, is_descendant, is_materialized_expression, is_owned_value, location_for_place,
    location_for_value, value_definition, OwnerAction, OwnerBlock, OwnerLocation,
};
use crate::ownership_cfg::OwnershipTerminator;
use crate::verified_ir::{FrontendExpressionKind, FrontendFunction, Type};

pub(super) fn finalize_owner_blocks(
    function: &FrontendFunction,
    function_index: u32,
    tracked_locations: &BTreeSet<OwnerLocation>,
    blocks: &mut [OwnerBlock],
) -> Result<(), String> {
    for cfg_block in &function.ownership_cfg.blocks {
        if let OwnershipTerminator::Try {
            operand,
            result,
            success,
            error,
            ..
        } = &cfg_block.terminator
        {
            if is_owned_value(function, *operand) {
                let try_value = expr(function, *result)?;
                if !matches!(&try_value.kind, FrontendExpressionKind::Try(value) if *value == *operand)
                {
                    return Err(format!(
                        "Try ValueId {} no corresponde al operando ValueId {}",
                        result.0, operand.0
                    ));
                }
                let payload_type = match &expr(function, *operand)?.ty {
                    Type::Vega { head, args, .. } if head == "Result" => args
                        .first()
                        .cloned()
                        .unwrap_or_else(|| Type::Unknown("Result sin payload Ok".into())),
                    _ => Type::Unknown("payload Ok de Try no resuelto".into()),
                };
                let success_block = blocks
                    .iter_mut()
                    .find(|block| block.id == *success)
                    .ok_or_else(|| format!("bloque success {success} de Try inexistente"))?;
                let source = location_for_value(function, *operand)?;
                let first_drop = success_block
                    .actions
                    .iter()
                    .position(|action| match action {
                        OwnerAction::Drop { place, .. } => {
                            let location = location_for_place(place);
                            location == source || is_descendant(&source, &location)
                        }
                        OwnerAction::DropLocation { location, .. } => {
                            location == &source || is_descendant(&source, location)
                        }
                        _ => false,
                    });
                let before_drop = first_drop.unwrap_or(success_block.actions.len());
                let mut insert_at = success_block
                    .actions
                    .iter()
                    .enumerate()
                    .take(before_drop)
                    .filter_map(|(index, action)| {
                        matches!(action, OwnerAction::EndBorrow { .. }).then_some(index + 1)
                    })
                    .next_back()
                    .unwrap_or(0);
                if is_owned_value(function, *operand)
                    && is_materialized_expression(function, *operand)
                {
                    let definition = value_definition(function, function_index, *operand)?;
                    success_block.actions.insert(
                        insert_at,
                        OwnerAction::Materialize {
                            owner: definition.id,
                            value: *operand,
                            location: definition.location.clone(),
                        },
                    );
                    insert_at += 1;
                }
                success_block.actions.insert(
                    insert_at,
                    OwnerAction::UnwrapTry {
                        source,
                        result: location_for_value(function, *result)?,
                        payload_type,
                    },
                );
                if let Some(error_block) = blocks.iter_mut().find(|block| block.id == *error) {
                    if let Some(propagate_at) = error_block.actions.iter().position(|action|
                        matches!(action, OwnerAction::Propagate { operand: value, .. } if *value == *operand))
                    {
                        if is_owned_value(function, *operand) && is_materialized_expression(function, *operand) {
                            let definition = value_definition(function, function_index, *operand)?;
                            error_block.actions.insert(propagate_at, OwnerAction::Materialize {
                                owner: definition.id, value: *operand, location: definition.location.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    // Los temporales SSA no siempre pertenecen a un scope léxico. En cada
    // salida terminal se programa su Drop condicional: si ya se movieron a un
    // contenedor/retorno, el slot está vacío y no se destruye dos veces.
    let temporary_locations: BTreeSet<_> = function
        .temporary_values
        .iter()
        .filter(|(value, _)| is_owned_value(function, *value))
        .map(|(_, local)| OwnerLocation::Local(*local))
        .filter(|location| tracked_locations.contains(location))
        .collect();
    for block in blocks {
        if matches!(
            block.terminator,
            OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable
        ) {
            for location in &temporary_locations {
                let already_dropped = block.actions.iter().any(|action| match action {
                    OwnerAction::Drop { place, .. } => location_for_place(place) == *location,
                    OwnerAction::DropLocation {
                        location: dropped, ..
                    } => *dropped == *location,
                    _ => false,
                });
                if !already_dropped {
                    block.actions.push(OwnerAction::DropLocation {
                        location: location.clone(),
                        conditional: true,
                    });
                }
            }
        }
    }
    Ok(())
}
