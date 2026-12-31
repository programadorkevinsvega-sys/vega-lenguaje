use std::collections::{BTreeSet, VecDeque};

use super::cfg_successors::cfg_successors;
use super::terminator_targets::terminator_targets;
use super::transfer_event::transfer_event;
use super::{
    FlowState, FrontendExpressionKind, FrontendFunction, LocalId, OwnershipCfg,
    OwnershipInstruction, OwnershipOperation, OwnershipTerminator, ParamMode, PlacePath,
    PlaceState, Type, ValueId,
};

pub(crate) fn verify(function: &FrontendFunction, cfg: &OwnershipCfg) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if cfg.blocks.is_empty() || cfg.entry as usize >= cfg.blocks.len() {
        return Err(vec![
            "ownership CFG sin bloque de entrada válido".to_string()
        ]);
    }

    for (index, block) in cfg.blocks.iter().enumerate() {
        if block.id as usize != index {
            errors.push(format!("ownership CFG: bloque {} fuera de orden", block.id));
        }
        for target in terminator_targets(&block.terminator) {
            if target as usize >= cfg.blocks.len() {
                errors.push(format!(
                    "ownership CFG: el bloque {} salta al destino inexistente {}",
                    block.id, target
                ));
            }
        }
        for instruction in &block.instructions {
            let OwnershipInstruction::Operation(operation) = instruction else {
                continue;
            };
            let expression_exists = |value: ValueId| {
                function
                    .expressions
                    .get(value.0 as usize)
                    .is_some_and(|expression| expression.id == value)
            };
            let local_exists = |local: LocalId| {
                function
                    .locals
                    .get(local.0 as usize)
                    .is_some_and(|declaration| declaration.id == local)
            };
            match operation {
                OwnershipOperation::Declare { local, value }
                | OwnershipOperation::AssignLocal { local, value }
                    if !local_exists(*local) || !expression_exists(*value) =>
                {
                    errors.push(format!(
                        "ownership CFG: operación de binding inválida en bloque {}",
                        block.id
                    ));
                }
                OwnershipOperation::AssignPlace { target, value }
                    if !expression_exists(*target) || !expression_exists(*value) =>
                {
                    errors.push(format!(
                        "ownership CFG: operación de asignación de lugar inválida en bloque {}",
                        block.id
                    ));
                }
                OwnershipOperation::BindPattern { source, local }
                    if !local_exists(*local) || !local_exists(source.local) =>
                {
                    errors.push(format!(
                        "ownership CFG: binding de patrón inválido en bloque {}",
                        block.id
                    ));
                }
                OwnershipOperation::Invoke { call }
                    if !function
                        .expressions
                        .get(call.0 as usize)
                        .is_some_and(|expression| {
                            expression.id == *call
                                && matches!(&expression.kind, FrontendExpressionKind::Call { .. })
                        }) =>
                {
                    errors.push(format!("ownership CFG: Invoke referencia una llamada inexistente o inválida en bloque {}", block.id));
                }
                OwnershipOperation::Evaluate(value) if !expression_exists(*value) => {
                    errors.push(format!(
                        "ownership CFG: Evaluate referencia ValueId inexistente en bloque {}",
                        block.id
                    ));
                }
                _ => {}
            }
        }
        match &block.terminator {
            OwnershipTerminator::Branch { condition, .. } => {
                if function.expressions.get(condition.0 as usize).is_none_or(|expr| expr.ty != Type::Bool) {
                    errors.push(format!("ownership CFG: condición no Bool en bloque {}", block.id));
                }
            }
            OwnershipTerminator::Match { scrutinee, .. } => {
                if function.expressions.get(scrutinee.0 as usize).is_none() {
                    errors.push(format!("ownership CFG: scrutinee inexistente en bloque {}", block.id));
                }
            }
            OwnershipTerminator::ForNext { iterable, .. }
                if function.expressions.get(iterable.0 as usize).is_none() =>
            {
                errors.push(format!("ownership CFG: iterable inexistente en bloque {}", block.id));
            }
            OwnershipTerminator::ForNext { .. } => {}
            OwnershipTerminator::Try { operand, .. }
                if function.expressions.get(operand.0 as usize).is_none_or(|expression| {
                    !matches!(&expression.ty, Type::Vega { head, .. } if head == "Option" || head == "Result")
                }) =>
            {
                errors.push(format!(
                    "ownership CFG: ? requiere un operando Option o Result válido en bloque {}",
                    block.id
                ));
            }
            OwnershipTerminator::Try {
                operand, result, ..
            } if function.expressions.get(result.0 as usize).is_none_or(|expression| {
                expression.id != *result
                    || !matches!(expression.kind, FrontendExpressionKind::Try(value) if value == *operand)
            }) => {
                errors.push(format!(
                    "ownership CFG: Try no conserva el ValueId resultado correspondiente en bloque {}",
                    block.id
                ));
            }
            OwnershipTerminator::Propagate {
                operand, result, ..
            }
                if function.expressions.get(operand.0 as usize).is_none_or(|expression| {
                    !matches!(&expression.ty, Type::Vega { head, .. } if head == "Option" || head == "Result")
                }) || function.expressions.get(result.0 as usize).is_none_or(|expression| {
                    expression.id != *result
                        || !matches!(expression.kind, FrontendExpressionKind::Try(value) if value == *operand)
                }) =>
            {
                errors.push(format!(
                    "ownership CFG: propagación de un valor que no es Option/Result en bloque {}",
                    block.id
                ));
            }
            _ => {}
        }
    }
    for block in &cfg.blocks {
        if let OwnershipTerminator::Propagate {
            operand,
            result,
            error_conversion,
        } = &block.terminator
        {
            let has_matching_try = cfg.blocks.iter().any(|candidate| {
                matches!(
                    &candidate.terminator,
                    OwnershipTerminator::Try {
                        operand: try_operand,
                        result: try_result,
                        error_conversion: try_conversion,
                        error,
                        ..
                    } if try_operand == operand
                        && try_result == result
                        && try_conversion == error_conversion
                        && *error == block.id
                )
            });
            if !has_matching_try {
                errors.push(format!(
                    "ownership CFG: Propagate de ValueId {} no corresponde a la rama error de un Try en bloque {}",
                    result.0, block.id
                ));
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let successors = cfg_successors(cfg);
    let mut reachable = BTreeSet::new();
    let mut reach_queue = VecDeque::from([cfg.entry]);
    while let Some(block) = reach_queue.pop_front() {
        if !reachable.insert(block) {
            continue;
        }
        if let Some(next) = successors.get(block as usize) {
            reach_queue.extend(next.iter().copied());
        }
    }
    if reachable.len() != cfg.blocks.len() {
        for block in 0..cfg.blocks.len() {
            if !reachable.contains(&(block as u32)) {
                errors.push(format!("ownership CFG: bloque inalcanzable {block}"));
            }
        }
        return Err(errors);
    }

    let mut incoming: Vec<Option<FlowState>> = vec![None; cfg.blocks.len()];
    let mut initial = FlowState::default();
    for parameter in &function.params {
        initial
            .places
            .insert(PlacePath::root(parameter.local), PlaceState::Initialized);
    }
    incoming[cfg.entry as usize] = Some(initial);
    let mut queue = VecDeque::from([cfg.entry]);
    let mut queued = BTreeSet::from([cfg.entry]);
    let mut iterations = 0usize;

    while let Some(block_id) = queue.pop_front() {
        queued.remove(&block_id);
        iterations += 1;
        if iterations > cfg.blocks.len().saturating_mul(4096).max(4096) {
            errors.push("ownership CFG: el análisis no converge al punto fijo".to_string());
            break;
        }
        let Some(mut state) = incoming[block_id as usize].clone() else {
            continue;
        };
        let block = &cfg.blocks[block_id as usize];
        for (index, instruction) in block.instructions.iter().enumerate() {
            if let OwnershipInstruction::Event(event) = instruction {
                transfer_event(function, block_id, index, event, &mut state, &mut errors);
            }
        }

        if matches!(
            &block.terminator,
            OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable
        ) {
            for (loan, active) in &state.loans {
                errors.push(format!(
                    "ownership CFG: préstamo {} de LocalId {} sigue activo al salir del bloque {}",
                    loan.0,
                    active
                        .origins
                        .iter()
                        .next()
                        .map_or(0, |origin| origin.local.0),
                    block_id
                ));
            }
            for local in &function.locals {
                if !local.ty.is_resource() {
                    continue;
                }
                if function.params.iter().any(|parameter| {
                    parameter.local == local.id && parameter.mode != ParamMode::Own
                }) {
                    continue;
                }
                let place = PlacePath::root(local.id);
                let place_state = state.state_of(&place);
                if matches!(place_state, PlaceState::Initialized | PlaceState::Maybe) {
                    errors.push(format!(
                        "ownership CFG: '{}' sale del bloque {} sin Drop ni transferencia",
                        local.name, block_id
                    ));
                }
            }
        }

        for successor in successors.get(block_id as usize).into_iter().flatten() {
            let slot = &mut incoming[*successor as usize];
            let next = match slot {
                None => state.clone(),
                Some(previous) => {
                    let joined = previous.join(&state);
                    if joined.incompatible_loans && !previous.incompatible_loans {
                        errors.push(format!(
                            "ownership CFG: préstamos incompatibles al unir caminos en bloque {}",
                            successor
                        ));
                    }
                    joined
                }
            };
            if slot.as_ref() != Some(&next) {
                *slot = Some(next);
                if queued.insert(*successor) {
                    queue.push_back(*successor);
                }
            }
        }
    }

    errors.sort();
    errors.dedup();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
