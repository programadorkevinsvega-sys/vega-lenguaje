use super::ident;
use super::BTreeSet;
use super::Type;

pub(super) fn is_list_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.as_slice() == [Type::I64]
    )
}

pub(super) fn is_list_string(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.as_slice() == [Type::String]
    )
}

pub(super) fn list_element_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.len() == 1 => args.first(),
        _ => None,
    }
}

pub(super) fn is_nominal_owned_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if !matches!(head.as_str(),
            "Unit" | "Bool" | "Int" | "UInt" | "Float" | "Char"
            | "I8" | "I16" | "I32" | "I64" | "I128"
            | "U8" | "U16" | "U32" | "U64" | "U128"
            | "F32" | "F64" | "String" | "str" | "List" | "Map"
            | "Set" | "Option" | "Result" | "Error" | "Box" | "Shared"
            | "Weak" | "Mutex")
    )
}

pub(super) fn is_supported_list(ty: &Type) -> bool {
    list_element_type(ty).is_some_and(|element| {
        matches!(element, Type::I64 | Type::Bool | Type::String)
            || is_nominal_owned_type(element)
            || is_supported_list(element)
            || is_supported_map(element)
    })
}

pub(super) fn is_supported_recursive_list(ty: &Type) -> bool {
    list_element_type(ty).is_some_and(|element| {
        matches!(element, Type::I64 | Type::Bool | Type::String)
            || is_nominal_owned_type(element)
            || is_supported_recursive_list(element)
    })
}

pub(super) fn list_elements_have_verified_struct_layout(
    ty: &Type,
    structs: &BTreeSet<String>,
) -> bool {
    let Some(element) = list_element_type(ty) else {
        return false;
    };
    if matches!(element, Type::I64 | Type::Bool | Type::String) {
        return true;
    }
    if let Type::Vega {
        head,
        args,
        ownership: crate::verified_ir::ValueOwnership::Owned,
    } = element
    {
        if head == "List" && args.len() == 1 {
            return list_elements_have_verified_struct_layout(element, structs);
        }
        return args.is_empty() && structs.contains(head);
    }
    false
}

pub(super) fn list_element_mangle(ty: &Type) -> Option<String> {
    type_mangle(list_element_type(ty)?)
}

pub(super) fn list_storage_type(ty: &Type) -> Option<String> {
    if is_list_i64(ty) {
        Some("lg_list_i64".into())
    } else if is_list_string(ty) {
        Some("lg_list_owned_str".into())
    } else if is_supported_list(ty) {
        Some(format!("lg_list_{}", list_element_mangle(ty)?))
    } else {
        None
    }
}

pub(super) fn owned_list_type(ty: &Type) -> Option<String> {
    if is_list_i64(ty) {
        Some("lg_owned_list_i64".into())
    } else if is_list_string(ty) {
        Some("lg_owned_list_owned_str".into())
    } else if is_supported_list(ty) {
        Some(format!("lg_owned_list_{}", list_element_mangle(ty)?))
    } else {
        None
    }
}

pub(super) fn list_view_type(ty: &Type) -> Option<String> {
    if is_list_i64(ty) {
        Some("lg_list_i64_view".into())
    } else if is_list_string(ty) {
        Some("lg_list_owned_str_view".into())
    } else if is_supported_list(ty) {
        Some(format!("lg_list_{}_view", list_element_mangle(ty)?))
    } else {
        None
    }
}

pub(super) fn is_option_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega { head, args, .. }
            if head == "Option" && args.as_slice() == [Type::I64]
    )
}

pub(super) fn option_payload_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega { head, args, .. } if head == "Option" && args.len() == 1 => args.first(),
        _ => None,
    }
}

pub(super) fn map_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega { head, args, .. } if head == "Map" && args.len() == 2 => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

pub(super) fn map_key_type(ty: &Type) -> Option<&Type> {
    map_types(ty).map(|(key, _)| key)
}

pub(super) fn map_value_type(ty: &Type) -> Option<&Type> {
    map_types(ty).map(|(_, value)| value)
}

pub(super) fn supported_map_value(ty: &Type) -> bool {
    matches!(ty, Type::I64 | Type::Bool | Type::String)
        || is_supported_list(ty)
        || is_supported_map(ty)
}

pub(super) fn supports_map_option_value(ty: &Type) -> bool {
    matches!(ty, Type::I64 | Type::Bool) || ty.is_resource()
}

pub(super) fn is_supported_option(ty: &Type) -> bool {
    option_payload_type(ty).is_some_and(|payload| {
        *payload == Type::I64 || matches!(payload, Type::Bool) || supported_map_value(payload)
    })
}

pub(super) fn is_supported_map(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if head == "Map"
    ) && map_types(ty).is_some_and(|(key, value)| {
        matches!(key, Type::I64 | Type::String) && supported_map_value(value)
    })
}

pub(super) fn is_cloneable_map(ty: &Type) -> bool {
    map_types(ty).is_some_and(|(key, value)| {
        matches!(key, Type::I64 | Type::String) && is_cloneable_map_value(value)
    })
}

fn is_cloneable_map_value(ty: &Type) -> bool {
    matches!(ty, Type::I64 | Type::Bool | Type::String)
        || list_element_type(ty).is_some_and(is_cloneable_map_value)
        || map_types(ty).is_some_and(|(key, value)| {
            matches!(key, Type::I64 | Type::String) && is_cloneable_map_value(value)
        })
}

pub(super) fn result_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "Result" && args.len() == 2 => Some((&args[0], &args[1])),
        _ => None,
    }
}

pub(super) fn is_error_type(ty: &Type) -> bool {
    matches!(ty, Type::Resource(name) if name == "Error")
        || matches!(ty, Type::Vega { head, args, .. } if head == "Error" && args.is_empty())
}

pub(super) fn is_supported_result(ty: &Type) -> bool {
    result_types(ty).is_some_and(|(ok, error)| {
        result_component_supported(ok) && result_component_supported(error)
    })
}

pub(super) fn result_component_supported(ty: &Type) -> bool {
    matches!(ty, Type::Unit | Type::Bool | Type::I64 | Type::String)
        || is_error_type(ty)
        || is_nominal_owned_type(ty)
        || result_types(ty).is_some_and(|(ok, error)| {
            result_component_supported(ok) && result_component_supported(error)
        })
        || option_payload_type(ty).is_some_and(result_component_supported)
        || is_supported_list(ty)
        || is_supported_map(ty)
}

pub(super) fn type_mangle(ty: &Type) -> Option<String> {
    match ty {
        Type::Unit => Some("Unit".into()),
        Type::I64 => Some("Int".into()),
        Type::Bool => Some("Bool".into()),
        Type::String => Some("Str".into()),
        ty if is_supported_list(ty) => Some(format!("List_{}", list_element_mangle(ty)?)),
        ty if is_supported_map(ty) => map_mangle(ty),
        ty if is_supported_result(ty) => {
            let (ok, error) = result_types(ty)?;
            Some(format!(
                "Result_{}_{}",
                type_mangle(ok)?,
                type_mangle(error)?
            ))
        }
        Type::Resource(name) => Some(ident(name)),
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } => {
            let mut name = ident(head);
            for argument in args {
                name.push('_');
                name.push_str(&type_mangle(argument)?);
            }
            Some(name)
        }
        _ => None,
    }
}

pub(super) fn option_type_name(payload: &Type) -> Option<String> {
    if *payload == Type::I64 {
        Some("lg_option_i64".into())
    } else {
        Some(format!("lg_option_{}", type_mangle(payload)?))
    }
}

pub(super) fn option_type_name_for(ty: &Type) -> Option<String> {
    option_type_name(option_payload_type(ty)?)
}

pub(super) fn map_mangle(ty: &Type) -> Option<String> {
    let (key, value) = map_types(ty)?;
    Some(format!("Map_{}_{}", type_mangle(key)?, type_mangle(value)?))
}

pub(super) fn map_storage_type(ty: &Type) -> Option<String> {
    map_mangle(ty).map(|name| format!("lg_{name}"))
}

pub(super) fn owned_map_type(ty: &Type) -> Option<String> {
    map_mangle(ty).map(|name| format!("lg_owned_{name}"))
}
