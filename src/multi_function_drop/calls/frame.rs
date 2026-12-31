use super::super::place_helpers::{
    empty_frame_slots, install_pending, local_declaration, pending_child_identities,
    pending_root_identity,
};
use super::super::state::{
    DropArgumentOwnerPathIds, DropOwnerId, DropOwnerPathIds, ExecutionState, FrameOutcome,
    PendingCallTransfers, PendingValue,
};
use super::resolution::validate_call_shape;
use crate::drop_glue::{DropPathExit, DropPathSlots};
use crate::ownership_cfg::PlacePath;
use crate::verified_ir::{FrontendExpression, FrontendFunction, ParamMode, ValueId};
use std::collections::BTreeMap;

pub(in crate::multi_function_drop) struct PreparedCalleeFrame {
    pub(in crate::multi_function_drop) slots: DropPathSlots,
    pub(in crate::multi_function_drop) owners: BTreeMap<PlacePath, DropOwnerId>,
    pub(in crate::multi_function_drop) receiver_owner: Option<DropOwnerId>,
    pub(in crate::multi_function_drop) receiver_child_owners: DropOwnerPathIds,
    pub(in crate::multi_function_drop) argument_owners: Vec<(usize, DropOwnerId)>,
    pub(in crate::multi_function_drop) argument_child_owners: DropArgumentOwnerPathIds,
}

pub(in crate::multi_function_drop) fn prepare_callee_frame(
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

pub(in crate::multi_function_drop) fn finish_frame(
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
