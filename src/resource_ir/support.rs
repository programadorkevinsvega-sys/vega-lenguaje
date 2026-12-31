use super::*;
use crate::frontend_model::{FrontendFunction, LocalId, Type, ValueId};

pub(super) fn type_head(ty: &Type) -> Option<&str> {
    match ty {
        Type::Vega { head, .. } => Some(head),
        Type::Resource(name) => Some(name),
        _ => None,
    }
}

pub(super) fn resource_owner(ty: &Type) -> bool {
    ty.is_resource()
        || matches!(
            type_head(ty),
            Some("List" | "Map" | "Option" | "Result" | "Shared" | "Weak" | "Mutex")
        )
}

pub(super) fn substitute_layout_parameters(
    ty: &crate::frontend_model::LayoutType,
    substitutions: &std::collections::BTreeMap<String, crate::frontend_model::LayoutType>,
) -> Option<crate::frontend_model::LayoutType> {
    use crate::frontend_model::LayoutType;
    match ty {
        LayoutType::Parameter(name) => substitutions.get(name).cloned(),
        LayoutType::Named { name, args } => Some(LayoutType::Named {
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| substitute_layout_parameters(argument, substitutions))
                .collect::<Option<Vec<_>>>()?,
        }),
        other => Some(other.clone()),
    }
}

pub(super) fn concrete_struct_field_types(
    layout: &ResourceTypeLayout,
    ty: &Type,
) -> Option<Vec<crate::frontend_model::LayoutType>> {
    let ResourceTypeLayoutKind::Struct { fields } = &layout.kind else {
        return None;
    };
    let Type::Vega { head, args, .. } = ty else {
        return None;
    };
    if head != &layout.name || args.len() != layout.generic_params.len() {
        return None;
    }
    let substitutions = layout
        .generic_params
        .iter()
        .zip(args)
        .map(|(parameter, argument)| {
            Some((
                parameter.name.clone(),
                crate::layout_contracts::layout_type_from_ir_type(argument).ok()?,
            ))
        })
        .collect::<Option<std::collections::BTreeMap<_, _>>>()?;
    fields
        .iter()
        .map(|field| substitute_layout_parameters(&field.ty, &substitutions))
        .collect()
}

pub(super) fn allocation_id(function_index: usize, value: ValueId) -> AllocationId {
    AllocationId(((function_index as u64) << 32) | u64::from(value.0))
}

pub(super) fn string_payload(value: &str) -> Result<(Vec<u8>, u32), String> {
    let bytes = value.as_bytes().to_vec();
    let byte_len = u32::try_from(bytes.len())
        .map_err(|_| "String literal excede el límite de IR".to_string())?;
    Ok((bytes, byte_len))
}

pub(super) fn verify_string_owner(
    function: &ResourceSsaFunction,
    value: ValueId,
    owner_slot: Option<LocalId>,
) -> Result<(), String> {
    let binding = function
        .owner_model
        .value_bindings
        .iter()
        .find(|binding| binding.value == value)
        .ok_or_else(|| format!("String ValueId {} no tiene binding de propietario", value.0))?;
    if binding.ty != Type::String {
        return Err(format!(
            "String ValueId {} tiene binding de tipo incompatible",
            value.0
        ));
    }
    let owner = binding.owner.ok_or_else(|| {
        format!(
            "String ValueId {} perdió su OwnerId en Resource SSA",
            value.0
        )
    })?;
    let definition = function
        .owner_model
        .definitions
        .iter()
        .find(|definition| definition.id == owner)
        .ok_or_else(|| format!("String ValueId {} referencia OwnerId inexistente", value.0))?;
    if definition.ty != Type::String
        || definition.origin != (crate::owner_model::OwnerOrigin::SsaValue { value })
    {
        return Err(format!(
            "String ValueId {} no conserva su definición propietaria canónica",
            value.0
        ));
    }
    let expected = owner_slot
        .map(crate::owner_model::OwnerLocation::Local)
        .unwrap_or(crate::owner_model::OwnerLocation::Temporary(value));
    if binding.location != expected || definition.location != expected {
        return Err(format!(
            "String ValueId {} no conserva la ubicación del propietario {:?}",
            value.0, expected
        ));
    }
    Ok(())
}

pub(super) fn verify_container_owner(
    function: &ResourceSsaFunction,
    value: ValueId,
    owner_slot: Option<LocalId>,
    kind: ContainerKind,
) -> Result<(), String> {
    let expected_head = match kind {
        ContainerKind::List => "List",
        ContainerKind::Map => "Map",
    };
    let binding = function
        .owner_model
        .value_bindings
        .iter()
        .find(|binding| binding.value == value)
        .ok_or_else(|| {
            format!(
                "{expected_head} ValueId {} no tiene binding de propietario",
                value.0
            )
        })?;
    if type_head(&binding.ty) != Some(expected_head) || !resource_owner(&binding.ty) {
        return Err(format!(
            "{expected_head} ValueId {} tiene tipo o clasificación de propiedad incompatible",
            value.0
        ));
    }
    let owner = binding.owner.ok_or_else(|| {
        format!("{expected_head} ValueId {} no tiene OwnerId; una colección propietaria no puede ser una vista", value.0)
    })?;
    let definition = function
        .owner_model
        .definitions
        .iter()
        .find(|definition| definition.id == owner)
        .ok_or_else(|| {
            format!(
                "{expected_head} ValueId {} referencia OwnerId inexistente",
                value.0
            )
        })?;
    let expected = owner_slot
        .map(crate::owner_model::OwnerLocation::Local)
        .unwrap_or(crate::owner_model::OwnerLocation::Temporary(value));
    if definition.ty != binding.ty
        || definition.origin != (crate::owner_model::OwnerOrigin::SsaValue { value })
        || binding.location != expected
        || definition.location != expected
    {
        return Err(format!(
            "{expected_head} ValueId {} no conserva su definición, ubicación y OwnerId canónicos",
            value.0
        ));
    }
    Ok(())
}

pub(super) fn mutation_element_id(
    container: ValueId,
    call: ValueId,
    role: ElementRole,
) -> DynamicElementId {
    DynamicElementId {
        container,
        ordinal: call.0,
        role,
    }
}

pub(super) fn expression(
    function: &FrontendFunction,
    id: ValueId,
) -> Result<&crate::frontend_model::FrontendExpression, String> {
    function
        .expressions
        .get(id.0 as usize)
        .filter(|expression| expression.id == id)
        .ok_or_else(|| format!("ValueId {} no existe", id.0))
}
