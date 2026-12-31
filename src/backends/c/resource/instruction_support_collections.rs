use super::{
    is_cloneable_map, is_list_i64, is_supported_list, is_supported_map, list_element_type,
    map_key_type, map_value_type, resource_value_by_id, ParamMode, ResourceSsaFunction,
};
use crate::verified_ir::ValueId;

pub(super) fn list_insert_supported(
    resource: &ResourceSsaFunction,
    container: &ValueId,
    element: &ValueId,
    id: &crate::resource_ir::DynamicElementId,
) -> bool {
    id.container == *container
        && id.role == crate::resource_ir::ElementRole::ListValue
        && resource
            .values
            .iter()
            .find(|candidate| candidate.id == *container)
            .is_some_and(|list| {
                is_supported_list(&list.ty)
                    && resource
                        .values
                        .iter()
                        .find(|candidate| candidate.id == *element)
                        .is_some_and(|value| list_element_type(&list.ty) == Some(&value.ty))
            })
}

pub(super) fn list_clone_supported(
    resource: &ResourceSsaFunction,
    call: &ValueId,
    base: &ValueId,
) -> bool {
    resource
        .values
        .iter()
        .find(|candidate| candidate.id == *call)
        .is_some_and(|call| {
            is_list_i64(&call.ty)
                && matches!(
                    &call.kind,
                    crate::resource_ir::ResourceValueOperation::Call {
                        callee: crate::resource_ir::ResourceCallable::Method {
                            receiver,
                            name,
                        },
                        arguments,
                        ..
                    } if *receiver == *base
                        && name == "clone"
                        && arguments.is_empty()
                )
        })
        && resource_value_by_id(resource, *base).is_some_and(|value| is_list_i64(&value.ty))
}

pub(super) fn map_clone_supported(
    resource: &ResourceSsaFunction,
    call: &ValueId,
    base: &ValueId,
) -> bool {
    resource
        .values
        .iter()
        .find(|candidate| candidate.id == *call)
        .is_some_and(|call| {
            is_cloneable_map(&call.ty)
                && matches!(
                    &call.kind,
                    crate::resource_ir::ResourceValueOperation::Call {
                        callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                        arguments,
                        receiver_mode: Some(ParamMode::Read),
                        ..
                    } if *receiver == *base && name == "clone" && arguments.is_empty()
                )
        })
        && resource
            .values
            .iter()
            .find(|candidate| candidate.id == *base)
            .is_some_and(|value| is_cloneable_map(&value.ty))
}

pub(super) fn list_mutate_supported(operation: &crate::resource_ir::ListOperation) -> bool {
    matches!(
        operation,
        crate::resource_ir::ListOperation::Push
            | crate::resource_ir::ListOperation::Pop
            | crate::resource_ir::ListOperation::Clear
    )
}

pub(super) fn map_insert_supported(
    resource: &ResourceSsaFunction,
    container: &ValueId,
    key: &ValueId,
    value: &ValueId,
    key_id: &crate::resource_ir::DynamicElementId,
    value_id: &crate::resource_ir::DynamicElementId,
) -> bool {
    key_id.container == *container
        && value_id.container == *container
        && key_id.role == crate::resource_ir::ElementRole::MapKey
        && value_id.role == crate::resource_ir::ElementRole::MapValue
        && key_id != value_id
        && resource_value_by_id(resource, *container).is_some_and(|map| is_supported_map(&map.ty))
        && resource_value_by_id(resource, *key)
            .zip(resource_value_by_id(resource, *container).and_then(|map| map_key_type(&map.ty)))
            .is_some_and(|(key, expected)| &key.ty == expected)
        && resource_value_by_id(resource, *value).is_some_and(|value| {
            resource_value_by_id(resource, *container).and_then(|map| map_value_type(&map.ty))
                == Some(&value.ty)
        })
}

pub(super) fn map_read_supported(resource: &ResourceSsaFunction, call: &ValueId) -> bool {
    resource_value_by_id(resource, *call).is_some_and(|call| {
        matches!(
            &call.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                ..
            } if resource.values.iter().find(|candidate| candidate.id == *receiver)
                .is_some_and(|receiver| is_supported_map(&receiver.ty))
                && matches!(
                    name.as_str(),
                    "get" | "contains_key" | "keys" | "values" | "len" | "is_empty"
                )
        )
    })
}

pub(super) fn list_read_supported(
    resource: &ResourceSsaFunction,
    call: &ValueId,
    container: &ValueId,
    operation: &crate::resource_ir::ListReadOperation,
    arguments: &[ValueId],
) -> Result<bool, String> {
    let Some(expression) = resource
        .values
        .iter()
        .find(|candidate| candidate.id == *call)
    else {
        return Err("ListRead ValueId fuera de rango".into());
    };
    let Some(list) = resource
        .values
        .iter()
        .find(|candidate| candidate.id == *container)
    else {
        return Err("ListRead receptor fuera de rango".into());
    };
    let crate::resource_ir::ListReadOperation::Get = operation;
    Ok(matches!(
        &expression.kind,
        crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } if *receiver == *container
            && name == "get"
            && call_arguments == arguments
            && is_list_i64(&list.ty)
    ))
}

pub(super) fn map_mutate_supported(resource: &ResourceSsaFunction, call: &ValueId) -> bool {
    resource_value_by_id(resource, *call).is_some_and(|call| {
        matches!(
            &call.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                ..
            } if resource.values.iter().find(|candidate| candidate.id == *receiver)
                .is_some_and(|receiver| is_supported_map(&receiver.ty))
                && matches!(name.as_str(), "insert" | "remove" | "clear")
        )
    })
}
