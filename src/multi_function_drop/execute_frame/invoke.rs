use super::super::calls::{prepare_callee_frame, resolve_function, PreparedCalleeFrame};
use super::super::place_helpers::{
    install_pending, local_declaration, pending_child_identities, pending_root_identity,
};
use super::super::state::{
    DropCallTrace, DropOwnerId, ExecutionContext, PendingCallTransfers, PendingValue,
};
use super::super::unwind::unwind_frame;
use super::execute_frame;
use crate::drop_glue::{DropPathExit, DropPathSlots, DropRuntime};
use crate::ownership_cfg::PlacePath;
use crate::verified_ir::{FrontendFunction, ValueId};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::multi_function_drop) enum InvokeOutcome {
    Continue,
    Unreachable,
}

pub(super) struct InvokeState<'a> {
    pub(super) slots: &'a mut DropPathSlots,
    pub(super) owners: &'a mut BTreeMap<PlacePath, DropOwnerId>,
    pub(super) pending_local: &'a mut Vec<(PlacePath, PendingValue)>,
    pub(super) pending_calls: &'a mut BTreeMap<ValueId, PendingCallTransfers>,
    pub(super) outgoing: &'a mut Vec<PendingValue>,
}

pub(in crate::multi_function_drop) fn execute_invoke<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    depth: usize,
    call: ValueId,
    state: &mut InvokeState<'_>,
) -> Result<InvokeOutcome, String> {
    let InvokeState {
        slots,
        owners,
        pending_local,
        pending_calls,
        outgoing,
    } = state;
    let expression = function
        .expressions
        .get(call.0 as usize)
        .filter(|expression| expression.id == call)
        .ok_or_else(|| format!("Invoke ValueId {} no existe en '{}'", call.0, function.name))?;
    let (callee, receiver) = resolve_function(context.module, function, expression)?;
    let transfers = pending_calls.remove(&call).unwrap_or_default();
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
        call,
        callee: callee.name.clone(),
        receiver_owner,
        receiver_child_owners,
        argument_owners,
        argument_child_owners,
        returned_owner: None,
        returned_child_owners: Vec::new(),
    });

    let outcome = execute_frame(context, callee, depth, callee_slots, callee_owners)?;
    if outcome.exit == DropPathExit::Unreachable {
        unwind_frame(
            context,
            function,
            slots,
            owners,
            pending_local,
            pending_calls,
            outgoing,
        )?;
        return Ok(InvokeOutcome::Unreachable);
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
        let temporary = function
            .temporary_values
            .iter()
            .find(|(value, _)| *value == call)
            .map(|(_, local)| *local)
            .ok_or_else(|| {
                format!(
                    "la llamada propietaria ValueId {} no tiene slot temporal de resultado",
                    call.0
                )
            })?;
        let destination = PlacePath::root(temporary);
        let declaration = local_declaration(function, temporary)?;
        if !declaration.ty.is_resource() || declaration.ty != expression.ty {
            return Err(format!(
                "el slot temporal de ValueId {} no conserva el tipo propietario del resultado",
                call.0
            ));
        }
        install_pending(returned, &destination, slots, owners, context.state)?;
        context.state.calls[trace_index].returned_owner = Some(id);
        context.state.calls[trace_index].returned_child_owners = child_ids;
    }
    Ok(InvokeOutcome::Continue)
}
