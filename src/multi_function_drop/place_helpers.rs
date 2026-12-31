use super::state::{DropOwnerId, DropOwnerPathIds, ExecutionState, PendingValue};
use crate::drop_glue::{put_drop_value_at_path, take_drop_value_at_path, DropPathSlots, DropValue};
use crate::ownership_cfg::PlacePath;
use crate::verified_ir::{FrontendFunction, LocalId, Type};
use std::collections::BTreeMap;

pub(crate) fn drop_value_contains_owner(value: &DropValue) -> bool {
    match value {
        DropValue::String(_)
        | DropValue::StringBuffer { .. }
        | DropValue::Error(_)
        | DropValue::External(_)
        | DropValue::Future { .. }
        | DropValue::List(_)
        | DropValue::Map(_)
        | DropValue::ListBuffer { .. }
        | DropValue::MapBuffer { .. } => true,
        DropValue::Struct(fields) => fields
            .values()
            .any(|value| value.as_deref().is_some_and(drop_value_contains_owner)),
        DropValue::Enum { fields, .. } => fields
            .iter()
            .any(|value| value.as_deref().is_some_and(drop_value_contains_owner)),
        DropValue::Option(value) => value.as_deref().is_some_and(drop_value_contains_owner),
        DropValue::Result(value) => match value {
            Ok(value) | Err(value) => drop_value_contains_owner(value),
        },
        DropValue::Unit | DropValue::Bool | DropValue::I64 | DropValue::F64 => false,
    }
}

pub(crate) fn place_is_within(place: &PlacePath, prefix: &PlacePath) -> bool {
    place.local == prefix.local
        && place.projections.len() >= prefix.projections.len()
        && place.projections[..prefix.projections.len()] == prefix.projections
}

pub(crate) fn local_declaration(
    function: &FrontendFunction,
    local: LocalId,
) -> Result<&crate::verified_ir::FrontendLocal, String> {
    function
        .locals
        .get(local.0 as usize)
        .filter(|declaration| declaration.id == local)
        .ok_or_else(|| {
            format!(
                "la función '{}' no declara LocalId {}",
                function.name, local.0
            )
        })
}

pub(crate) fn empty_frame_slots(function: &FrontendFunction) -> DropPathSlots {
    function
        .locals
        .iter()
        .map(|local| (local.id, None))
        .collect()
}

pub(crate) fn pending_root_identity(value: &PendingValue) -> Result<DropOwnerId, String> {
    value.owners.get(&Vec::new()).copied().ok_or_else(|| {
        format!(
            "la transferencia desde {:?} no conserva una identidad raíz",
            value.source
        )
    })
}

pub(super) fn pending_child_identities(value: &PendingValue) -> DropOwnerPathIds {
    value
        .owners
        .iter()
        .filter(|(path, _)| !path.is_empty())
        .map(|(path, id)| (path.clone(), *id))
        .collect()
}

pub(super) fn type_of_place(
    function: &FrontendFunction,
    place: &PlacePath,
) -> Result<Type, String> {
    if place.projections.is_empty() {
        return Ok(local_declaration(function, place.local)?.ty.clone());
    }
    function
        .expressions
        .iter()
        .find_map(|expression| {
            (crate::drop_glue::drop_path_place_of(function, expression.id).as_ref() == Some(place))
                .then(|| expression.ty.clone())
        })
        .ok_or_else(|| {
            format!(
                "no se pudo resolver el tipo de la proyección propietaria {:?} en '{}'",
                place, function.name
            )
        })
}

pub(super) fn take_pending(
    function: &FrontendFunction,
    source: &PlacePath,
    slots: &mut DropPathSlots,
    owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    state: &mut ExecutionState,
) -> Result<PendingValue, String> {
    let ty = type_of_place(function, source)?;
    let slot = slots
        .get_mut(&source.local)
        .ok_or_else(|| format!("falta el slot origen LocalId {}", source.local.0))?;
    let value = take_drop_value_at_path(slot, &source.projections)?
        .ok_or_else(|| format!("Move sin valor vivo en {:?}", source))?;
    let owners = state.take_owner_subtree(source, owners)?;
    Ok(PendingValue {
        source: source.clone(),
        ty,
        value,
        owners,
    })
}

pub(super) fn install_pending(
    pending: PendingValue,
    destination: &PlacePath,
    slots: &mut DropPathSlots,
    owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    state: &mut ExecutionState,
) -> Result<(), String> {
    let slot = slots
        .get_mut(&destination.local)
        .ok_or_else(|| format!("falta el slot de destino LocalId {}", destination.local.0))?;
    if destination.projections.is_empty() {
        if slot.is_some() {
            return Err(format!(
                "se intentó sobrescribir un propietario vivo en {:?}",
                destination
            ));
        }
        *slot = Some(pending.value);
    } else {
        put_drop_value_at_path(slot, &destination.projections, pending.value)?;
    }
    state.install_owner_subtree(destination, pending.owners, owners)
}
