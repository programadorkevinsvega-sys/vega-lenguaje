use std::collections::BTreeSet;

use super::{
    expr, is_owned_value, location_for_consumed_value, location_for_place, location_for_value,
    OwnerLocation,
};
use crate::ownership_cfg::{
    OwnershipEvent, OwnershipInstruction, OwnershipOperation, OwnershipTerminator,
};
use crate::verified_ir::{
    FrontendCallable, FrontendExpressionKind, FrontendFunction, ParamMode, ValueId,
};

fn collect_aggregate_child_locations(
    function: &FrontendFunction,
    value: ValueId,
    locations: &mut BTreeSet<OwnerLocation>,
    visited: &mut BTreeSet<ValueId>,
) -> Result<(), String> {
    if !visited.insert(value) {
        return Ok(());
    }
    match &expr(function, value)?.kind {
        FrontendExpressionKind::List(items) => {
            for item in items {
                if is_owned_value(function, *item) {
                    locations.insert(location_for_value(function, *item)?);
                }
                collect_aggregate_child_locations(function, *item, locations, visited)?;
            }
        }
        FrontendExpressionKind::Map(entries) => {
            for (key, value) in entries {
                for item in [key, value] {
                    if is_owned_value(function, *item) {
                        locations.insert(location_for_value(function, *item)?);
                    }
                    collect_aggregate_child_locations(function, *item, locations, visited)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn collect_block_deferred_transfers(
    function: &FrontendFunction,
    block: &crate::ownership_cfg::OwnershipBlock,
) -> Result<BTreeSet<OwnerLocation>, String> {
    let mut locations = BTreeSet::new();
    let mut visited = BTreeSet::new();
    match &block.terminator {
        OwnershipTerminator::Try { operand, .. }
        | OwnershipTerminator::Propagate { operand, .. } => {
            locations.insert(location_for_value(function, *operand)?);
            collect_aggregate_child_locations(function, *operand, &mut locations, &mut visited)?;
        }
        OwnershipTerminator::Return(Some(value)) => {
            if is_owned_value(function, *value) {
                locations.insert(location_for_value(function, *value)?);
            }
            collect_aggregate_child_locations(function, *value, &mut locations, &mut visited)?;
        }
        OwnershipTerminator::Match { scrutinee, .. } => {
            collect_aggregate_child_locations(function, *scrutinee, &mut locations, &mut visited)?;
        }
        OwnershipTerminator::ForNext { iterable, .. } => {
            collect_aggregate_child_locations(function, *iterable, &mut locations, &mut visited)?;
        }
        _ => {}
    }

    for instruction in &block.instructions {
        match instruction {
            OwnershipInstruction::Operation(OwnershipOperation::Declare { value, .. })
            | OwnershipInstruction::Operation(OwnershipOperation::AssignLocal { value, .. })
            | OwnershipInstruction::Operation(OwnershipOperation::Evaluate(value))
            | OwnershipInstruction::Operation(OwnershipOperation::AssignPlace { value, .. }) => {
                collect_aggregate_child_locations(function, *value, &mut locations, &mut visited)?;
            }
            OwnershipInstruction::Operation(OwnershipOperation::Invoke { call }) => {
                let call_expr = expr(function, *call)?;
                if let FrontendExpressionKind::Call {
                    callee,
                    arguments,
                    argument_modes,
                    receiver_mode,
                    ..
                } = &call_expr.kind
                {
                    for (index, argument) in arguments.iter().enumerate() {
                        collect_aggregate_child_locations(
                            function,
                            *argument,
                            &mut locations,
                            &mut visited,
                        )?;
                        if argument_modes.get(index) == Some(&ParamMode::Own)
                            && is_owned_value(function, *argument)
                        {
                            locations.insert(location_for_consumed_value(function, *argument)?);
                        }
                    }
                    if let (FrontendCallable::Method { receiver, .. }, Some(ParamMode::Own)) =
                        (callee, receiver_mode)
                    {
                        if is_owned_value(function, *receiver) {
                            locations.insert(location_for_consumed_value(function, *receiver)?);
                        }
                        collect_aggregate_child_locations(
                            function,
                            *receiver,
                            &mut locations,
                            &mut visited,
                        )?;
                    }
                }
            }
            OwnershipInstruction::Event(
                OwnershipEvent::Move { place }
                | OwnershipEvent::Read { place }
                | OwnershipEvent::BorrowShared { origin: place, .. }
                | OwnershipEvent::BorrowMut { origin: place, .. }
                | OwnershipEvent::Drop { place, .. },
            ) => {
                let location = location_for_place(place);
                for expression in &function.expressions {
                    if matches!(
                        expression.kind,
                        FrontendExpressionKind::List(_) | FrontendExpressionKind::Map(_)
                    ) && location_for_value(function, expression.id)? == location
                    {
                        collect_aggregate_child_locations(
                            function,
                            expression.id,
                            &mut locations,
                            &mut visited,
                        )?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(locations)
}
