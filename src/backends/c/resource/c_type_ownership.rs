use super::{
    ident, is_error_type, is_list_string, is_nominal_owned_type, is_option_i64, is_supported_list,
    is_supported_map, is_supported_result, list_view_type, map_mangle, map_storage_type,
    option_payload_type, option_type_name, option_type_name_for, owned_list_type, owned_map_type,
    supported_map_value, type_mangle, ParamMode, Type,
};
pub(super) fn c_type(ty: &Type, mode: Option<ParamMode>) -> Option<String> {
    if is_supported_result(ty) {
        return Some(format!("lg_{}", type_mangle(ty)?));
    }
    match ty {
        Type::String => Some(if mode == Some(ParamMode::Read) {
            "lg_str".into()
        } else {
            "lg_owned_str".into()
        }),
        Type::Bool => Some("bool".into()),
        Type::I64 => Some("int64_t".into()),
        Type::Unit => Some("lg_unit".into()),
        ty if is_supported_list(ty) => Some(if mode == Some(ParamMode::Read) {
            list_view_type(ty)?
        } else {
            owned_list_type(ty)?
        }),
        ty if is_option_i64(ty) => Some("lg_option_i64".into()),
        _ => None,
    }
}

pub(super) fn c_owned_type(ty: &Type, mode: Option<ParamMode>) -> Option<String> {
    if is_error_type(ty) {
        return Some("lg_Error".into());
    }
    if is_supported_result(ty) {
        return Some(format!("lg_{}", type_mangle(ty)?));
    }
    map_storage_type(ty)
        .and_then(|storage| match mode {
            Some(ParamMode::Read) => Some(storage),
            _ => owned_map_type(ty),
        })
        .or_else(|| c_type(ty, mode))
        .or_else(|| {
            option_payload_type(ty)
                .filter(|payload| **payload != Type::I64)
                .and_then(option_type_name)
        })
        .or_else(|| match ty {
            ty if is_list_string(ty) => Some(if mode == Some(ParamMode::Read) {
                "lg_list_owned_str_view".into()
            } else {
                "lg_owned_list_owned_str".into()
            }),
            Type::Resource(name) => Some(format!("lg_{}", ident(name))),
            Type::Vega { ownership, .. }
                if is_nominal_owned_type(ty)
                    && *ownership != crate::verified_ir::ValueOwnership::Unknown =>
            {
                Some(if mode == Some(ParamMode::Read) {
                    format!("const lg_{} *", type_mangle(ty)?)
                } else {
                    format!("lg_{}", type_mangle(ty)?)
                })
            }
            _ => None,
        })
}

pub(super) fn external_abi_type(ty: &Type, mode: ParamMode) -> Option<String> {
    if *ty == Type::String && mode == ParamMode::Read {
        Some("lg_str_view".into())
    } else {
        c_owned_type(ty, Some(mode))
    }
}

pub(super) fn c_owned_drop(ty: &Type) -> Option<String> {
    if is_supported_result(ty) {
        return Some(format!("lg_drop_{}", type_mangle(ty)?));
    }
    if is_error_type(ty) {
        return Some("lg_drop_Error".into());
    }
    match ty {
        Type::String => Some("lg_owned_str_drop".into()),
        Type::Vega { head, args, .. } if head == "String" && args.is_empty() => {
            Some("lg_owned_str_drop".into())
        }
        Type::Vega { head, args, .. }
            if args.is_empty()
                && matches!(
                    head.as_str(),
                    "Unit"
                        | "Bool"
                        | "Int"
                        | "UInt"
                        | "Float"
                        | "Char"
                        | "I8"
                        | "I16"
                        | "I32"
                        | "I64"
                        | "I128"
                        | "U8"
                        | "U16"
                        | "U32"
                        | "U64"
                        | "U128"
                        | "F32"
                        | "F64"
                ) =>
        {
            None
        }
        ty if is_supported_map(ty) => Some(format!("lg_owned_{}_drop", map_mangle(ty)?)),
        ty if is_list_string(ty) => Some("lg_drop_List_Str".into()),
        ty if is_supported_list(ty) => Some(format!("{}_drop", owned_list_type(ty)?)),
        ty if option_payload_type(ty)
            .is_some_and(|payload| *payload != Type::I64 && supported_map_value(payload)) =>
        {
            Some(format!(
                "lg_drop_Option_{}",
                type_mangle(option_payload_type(ty)?)?
            ))
        }
        Type::Resource(name)
            if !matches!(
                name.as_str(),
                "Unit"
                    | "Bool"
                    | "Int"
                    | "UInt"
                    | "Float"
                    | "Char"
                    | "I8"
                    | "I16"
                    | "I32"
                    | "I64"
                    | "I128"
                    | "U8"
                    | "U16"
                    | "U32"
                    | "U64"
                    | "U128"
                    | "F32"
                    | "F64"
            ) =>
        {
            Some(format!("lg_drop_{}", ident(name)))
        }
        Type::Vega { ownership, .. }
            if is_nominal_owned_type(ty)
                && *ownership == crate::verified_ir::ValueOwnership::Owned =>
        {
            Some(format!("lg_drop_{}", type_mangle(ty)?))
        }
        _ => None,
    }
}

pub(super) fn is_scalar_resource_type(ty: &Type) -> bool {
    let name = match ty {
        Type::Resource(name) => Some(name.as_str()),
        Type::Vega { head, args, .. } if args.is_empty() => Some(head.as_str()),
        _ => None,
    };
    name.is_some_and(|name| {
        matches!(
            name,
            "Unit"
                | "Bool"
                | "Int"
                | "UInt"
                | "Float"
                | "Char"
                | "I8"
                | "I16"
                | "I32"
                | "I64"
                | "I128"
                | "U8"
                | "U16"
                | "U32"
                | "U64"
                | "U128"
                | "F32"
                | "F64"
        )
    })
}

pub(super) fn c_move_symbol(ty: &Type) -> Option<String> {
    if is_supported_result(ty) {
        return Some(format!("lg_move_{}", type_mangle(ty)?));
    }
    if is_error_type(ty) {
        return Some("lg_move_Error".into());
    }
    match ty {
        Type::String => Some("lg_owned_str_move".into()),
        Type::Vega { head, args, .. } if head == "String" && args.is_empty() => {
            Some("lg_owned_str_move".into())
        }
        ty if is_supported_map(ty) => Some(format!("lg_owned_{}_move", map_mangle(ty)?)),
        ty if is_supported_list(ty) => Some(format!("{}_move", owned_list_type(ty)?)),
        ty if option_payload_type(ty)
            .is_some_and(|payload| *payload != Type::I64 && supported_map_value(payload)) =>
        {
            Some(format!("{}_move", option_type_name_for(ty)?))
        }
        Type::Resource(name) => Some(format!("lg_move_{}", ident(name))),
        Type::Vega { ownership, .. }
            if is_nominal_owned_type(ty)
                && *ownership == crate::verified_ir::ValueOwnership::Owned =>
        {
            Some(format!("lg_move_{}", type_mangle(ty)?))
        }
        _ => None,
    }
}

pub(super) fn c_has_active_state(ty: &Type) -> bool {
    matches!(ty, Type::String)
        || is_supported_list(ty)
        || is_supported_map(ty)
        || option_payload_type(ty).is_some_and(|payload| *payload != Type::I64)
}
