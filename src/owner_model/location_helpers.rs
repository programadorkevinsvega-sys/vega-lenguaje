use super::{OwnerDefinition, OwnerId, OwnerIdentityKind, OwnerLocation, OwnerOrigin};
use crate::ownership_cfg::{PlacePath, Projection};
use crate::verified_ir::{FrontendExpressionKind, FrontendFunction, ParamMode, ValueId};

pub(super) fn expr(
    function: &FrontendFunction,
    id: ValueId,
) -> Result<&crate::verified_ir::FrontendExpression, String> {
    function
        .expressions
        .get(id.0 as usize)
        .filter(|item| item.id == id)
        .ok_or_else(|| format!("ValueId {} inexistente en modelo de propietarios", id.0))
}

pub(super) fn location_for_value(
    function: &FrontendFunction,
    id: ValueId,
) -> Result<OwnerLocation, String> {
    let item = expr(function, id)?;
    match &item.kind {
        FrontendExpressionKind::Local(local) => Ok(OwnerLocation::Local(*local)),
        FrontendExpressionKind::Field { base, name } => Ok(OwnerLocation::Field {
            base: Box::new(location_for_value(function, *base)?),
            name: name.clone(),
        }),
        _ => {
            if let Some((_, local)) = function
                .temporary_values
                .iter()
                .find(|(value, _)| *value == id)
            {
                Ok(OwnerLocation::Local(*local))
            } else {
                Ok(OwnerLocation::Temporary(id))
            }
        }
    }
}

pub(super) fn location_for_place(place: &PlacePath) -> OwnerLocation {
    let mut location = OwnerLocation::Local(place.local);
    for projection in &place.projections {
        location = match projection {
            Projection::Field(name) => OwnerLocation::Field {
                base: Box::new(location),
                name: name.clone(),
            },
            Projection::VariantField { variant, index } => OwnerLocation::VariantField {
                base: Box::new(location),
                variant: variant.clone(),
                index: *index,
            },
            Projection::DynamicIndex => OwnerLocation::DynamicIndex {
                base: Box::new(location),
            },
        };
    }
    location
}

pub(super) fn location_for_consumed_value(
    function: &FrontendFunction,
    id: ValueId,
) -> Result<OwnerLocation, String> {
    // Must mirror OwnershipCfgBuilder::place_of: Local/Field remain their
    // original places; only computed expressions use temporary_values.
    location_for_value(function, id)
}

pub(super) fn is_materialized_expression(function: &FrontendFunction, id: ValueId) -> bool {
    expr(function, id).is_ok_and(|item| {
        !matches!(
            item.kind,
            FrontendExpressionKind::Local(_)
                | FrontendExpressionKind::Field { .. }
                | FrontendExpressionKind::Try(_)
        )
    })
}

pub(super) fn is_owned_value(function: &FrontendFunction, id: ValueId) -> bool {
    let Ok(item) = expr(function, id) else {
        return false;
    };
    if !item.ty.is_resource() {
        return false;
    }
    match &item.kind {
        FrontendExpressionKind::Local(local) => function
            .params
            .iter()
            .find(|parameter| parameter.local == *local)
            .map(|parameter| parameter.mode == ParamMode::Own)
            .unwrap_or(true),
        FrontendExpressionKind::Field { base, .. } => is_owned_value(function, *base),
        FrontendExpressionKind::Index { .. } => false,
        _ => true,
    }
}

pub(super) fn owner_id(function_index: u32, index: u32, kind: OwnerIdentityKind) -> OwnerId {
    OwnerId {
        function: function_index,
        index,
        kind,
    }
}

pub(super) fn checked_index(index: usize, context: &str) -> Result<u32, String> {
    u32::try_from(index).map_err(|_| format!("{context}: índice excede el espacio u32"))
}

pub(super) fn checked_payload_index(
    index: usize,
    multiplier: u32,
    offset: u32,
    context: &str,
) -> Result<u32, String> {
    checked_index(index, context)?
        .checked_mul(multiplier)
        .and_then(|value| value.checked_add(offset))
        .ok_or_else(|| format!("{context}: colisión potencial por desbordamiento de índice"))
}

fn ssa_owner_index(function: &FrontendFunction, id: ValueId) -> Result<u32, String> {
    expr(function, id)?;
    let mut next = 0u32;
    for item in &function.expressions {
        if !is_owned_value(function, item.id)
            || matches!(item.kind, FrontendExpressionKind::Local(_))
        {
            continue;
        }
        if item.id == id {
            return Ok(next);
        }
        next = next
            .checked_add(1)
            .ok_or_else(|| format!("demasiados valores SSA propietarios en '{}'", function.name))?;
    }
    Err(format!(
        "ValueId {} no tiene identidad SSA propietaria",
        id.0
    ))
}

pub(super) fn value_definition(
    function: &FrontendFunction,
    function_index: u32,
    id: ValueId,
) -> Result<OwnerDefinition, String> {
    let item = expr(function, id)?;
    let index = ssa_owner_index(function, id)?;
    Ok(OwnerDefinition {
        id: owner_id(function_index, index, OwnerIdentityKind::SsaValue),
        ty: item.ty.clone(),
        origin: match &item.kind {
            FrontendExpressionKind::Field { base, name } => OwnerOrigin::Field {
                value: id,
                parent: *base,
                name: name.clone(),
            },
            _ => OwnerOrigin::SsaValue { value: id },
        },
        location: location_for_value(function, id)?,
    })
}
