use super::place_helpers::{drop_value_contains_owner, local_declaration, place_is_within};
use super::state::DropOwnerId;
use super::state::{ExecutionContext, PendingCallTransfers, PendingValue};
use crate::drop_glue::{
    execute_drop_glue, take_drop_value_at_path, DropPathSlots, DropRuntime, DropValue,
};
use crate::layout_contracts::layout_type_from_ir_type;
use crate::ownership_cfg::PlacePath;
use crate::verified_ir::{FrontendFunction, LocalId, Type, ValueId};
use std::collections::BTreeMap;

pub(super) enum UnwindCleanupTarget {
    Local(LocalId),
    Pending(PendingValue),
}

struct UnwindCleanup {
    order: DropOwnerId,
    target: UnwindCleanupTarget,
}

pub(in crate::multi_function_drop) fn execute_typed_drop<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    ty: &Type,
    value: DropValue,
) -> Result<(), String> {
    let root = layout_type_from_ir_type(ty)?;
    match context.plans.get(&root) {
        Some(plan) => {
            if plan.root != root || !plan.is_fully_executable() {
                return Err(format!("DropGluePlan inválido o diferido para {:?}", root));
            }
            execute_drop_glue(plan, value, context.runtime)
        }
        None if drop_value_contains_owner(&value) => Err(format!(
            "el valor instrumentado de tipo {:?} contiene un recurso, pero falta su DropGluePlan",
            root
        )),
        None => Ok(()),
    }
}

fn destroy_pending_during_unwind<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    pending: PendingValue,
) -> Result<(), String> {
    let PendingValue {
        ty, value, owners, ..
    } = pending;
    for id in owners.values() {
        if !context.state.in_transit.remove(id) {
            return Err(format!(
                "el propietario {:?} no estaba en tránsito al limpiar una transferencia durante unwind",
                id
            ));
        }
        if !context.state.destroyed.insert(*id) {
            return Err(format!("doble destrucción durante unwind para {:?}", id));
        }
    }
    execute_typed_drop(context, &ty, value)
}

/// Cleans all remaining owned values in one caller/callee frame. Entries are
/// processed by descending owner ID, which follows the concrete acquisition
/// order even when a moved argument was still waiting in a pending call.
pub(super) fn unwind_frame<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    slots: &mut DropPathSlots,
    owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    pending_local: &mut Vec<(PlacePath, PendingValue)>,
    pending_calls: &mut BTreeMap<ValueId, PendingCallTransfers>,
    outgoing: &[PendingValue],
) -> Result<(), String> {
    if !outgoing.is_empty() {
        return Err(format!(
            "la función '{}' alcanzó panic con propietarios preparados para retorno",
            function.name
        ));
    }

    let mut cleanup = Vec::new();
    for (place, pending) in pending_local.drain(..).rev() {
        let order = pending
            .owners
            .values()
            .copied()
            .max()
            .unwrap_or(DropOwnerId(0));
        cleanup.push(UnwindCleanup {
            order,
            target: UnwindCleanupTarget::Pending(pending),
        });
        let _ = place;
    }
    for (_, mut transfers) in std::mem::take(pending_calls).into_iter().rev() {
        for (_, pending) in std::mem::take(&mut transfers.arguments).into_iter().rev() {
            let order = pending
                .owners
                .values()
                .copied()
                .max()
                .unwrap_or(DropOwnerId(0));
            cleanup.push(UnwindCleanup {
                order,
                target: UnwindCleanupTarget::Pending(pending),
            });
        }
        if let Some(pending) = transfers.receiver.take() {
            let order = pending
                .owners
                .values()
                .copied()
                .max()
                .unwrap_or(DropOwnerId(0));
            cleanup.push(UnwindCleanup {
                order,
                target: UnwindCleanupTarget::Pending(pending),
            });
        }
    }

    for local in function.locals.iter().rev() {
        let place = PlacePath::root(local.id);
        let order = owners
            .iter()
            .filter(|(owner_place, _)| place_is_within(owner_place, &place))
            .map(|(_, id)| *id)
            .max();
        if let Some(order) = order {
            cleanup.push(UnwindCleanup {
                order,
                target: UnwindCleanupTarget::Local(local.id),
            });
        }
    }

    cleanup.sort_by_key(|entry| std::cmp::Reverse(entry.order));
    for item in cleanup {
        match item.target {
            UnwindCleanupTarget::Pending(pending) => {
                destroy_pending_during_unwind(context, pending)?;
            }
            UnwindCleanupTarget::Local(local) => {
                let place = PlacePath::root(local);
                let declaration = local_declaration(function, local)?;
                let slot = slots.get_mut(&local).ok_or_else(|| {
                    format!(
                        "falta el slot LocalId {} al limpiar el frame '{}' durante unwind",
                        local.0, function.name
                    )
                })?;
                let value = take_drop_value_at_path(slot, &[])?.ok_or_else(|| {
                    format!(
                        "el frame '{}' conserva identidad de propietario para LocalId {} sin valor vivo",
                        function.name, local.0
                    )
                })?;
                context.state.mark_destroyed(&place, owners)?;
                execute_typed_drop(context, &declaration.ty, value)?;
            }
        }
    }

    if !owners.is_empty() {
        return Err(format!(
            "el unwind de '{}' dejó {} identidades de propietario locales sin destruir",
            function.name,
            owners.len()
        ));
    }
    context.state.unwound_frames.push(function.name.clone());
    Ok(())
}
