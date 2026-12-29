//! Backend C directo para el subconjunto verificado de Resource SSA.
//! No recibe AST ni reconstruye decisiones de ownership.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::resource_ir::{ResourceInstruction, ResourceSsaFunction, ResourceSsaModule};
#[cfg(test)]
use crate::verified_ir::FrontendModule;
use crate::verified_ir::{FrontendBinaryOp, ParamMode, Type, ValueId};

const MAP_TEMPLATE: &str = include_str!("map_template.h");

#[derive(Debug, Clone)]
pub struct Error {
    pub function: String,
    pub message: String,
}

type Result<T> = std::result::Result<T, Error>;

fn err(function: &str, message: impl Into<String>) -> Error {
    Error {
        function: function.into(),
        message: message.into(),
    }
}

fn ident(value: &str) -> String {
    let mut output = String::new();
    for (index, ch) in value.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if index == 0 && ch.is_ascii_digit() {
                output.push('_');
            }
            output.push(ch);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "_vega".into()
    } else {
        output
    }
}

fn external_symbol(name: &str) -> String {
    let normalized = name.replace("::", "_").replace('.', "_");
    format!("vega_{}", ident(&normalized))
}

fn external_method_name(
    external_calls: &[String],
    receiver: &Type,
    method: &str,
) -> Option<String> {
    let type_name = match receiver {
        Type::Resource(type_name) => type_name,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if is_nominal_owned_type(receiver) => head,
        _ => return None,
    };
    let expected = format!("{type_name}::{method}");
    external_calls
        .iter()
        .find(|name| **name == expected)
        .cloned()
}

fn unify_external_type(
    pattern: &Type,
    actual: &Type,
    generic_params: &[String],
    substitutions: &mut HashMap<String, Type>,
) -> bool {
    match pattern {
        Type::Unknown(name) if generic_params.iter().any(|generic| generic == name) => {
            if matches!(actual, Type::Unknown(_) | Type::AnyRead) {
                return false;
            }
            match substitutions.get(name) {
                Some(previous) => previous == actual,
                None => {
                    substitutions.insert(name.clone(), actual.clone());
                    true
                }
            }
        }
        Type::Vega {
            head: expected_head,
            args: expected_args,
            ..
        } => match actual {
            Type::Vega { head, args, .. }
                if head == expected_head && args.len() == expected_args.len() =>
            {
                expected_args.iter().zip(args).all(|(pattern, actual)| {
                    unify_external_type(pattern, actual, generic_params, substitutions)
                })
            }
            _ => false,
        },
        Type::Ref {
            kind: expected_kind,
            pointee,
        } => {
            matches!(actual, Type::Ref { kind, pointee: actual } if kind == expected_kind && unify_external_type(pointee, actual, generic_params, substitutions))
        }
        _ => pattern == actual,
    }
}

fn external_generic_symbol(
    declarations: &[crate::resource_ir::ResourceExternalGeneric],
    name: &str,
    arguments: &[Type],
    return_type: &Type,
) -> Option<String> {
    let declaration = declarations
        .iter()
        .find(|declaration| declaration.name == name)?;
    if declaration.parameter_types.len() != arguments.len() {
        return None;
    }
    let mut substitutions = HashMap::new();
    if !declaration
        .parameter_types
        .iter()
        .zip(arguments)
        .all(|(pattern, actual)| {
            unify_external_type(
                pattern,
                actual,
                &declaration.generic_params,
                &mut substitutions,
            )
        })
        || !unify_external_type(
            &declaration.return_type,
            return_type,
            &declaration.generic_params,
            &mut substitutions,
        )
    {
        return None;
    }
    let suffix = declaration
        .generic_params
        .iter()
        .map(|generic| type_mangle(substitutions.get(generic)?))
        .collect::<Option<Vec<_>>>()?
        .join("_");
    Some(format!("{}__{}", external_symbol(name), suffix))
}

fn c_bytes(bytes: &[u8]) -> String {
    let mut output = String::from("\"");
    for byte in bytes {
        output.push_str(&format!("\\{:03o}", byte));
    }
    output.push('"');
    output
}

fn owner_kind(kind: crate::owner_model::OwnerIdentityKind) -> u32 {
    match kind {
        crate::owner_model::OwnerIdentityKind::Parameter => 0,
        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
        crate::owner_model::OwnerIdentityKind::Projection => 2,
        crate::owner_model::OwnerIdentityKind::Phi => 3,
        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
    }
}

fn is_list_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.as_slice() == [Type::I64]
    )
}

fn is_list_string(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.as_slice() == [Type::String]
    )
}

fn list_element_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.len() == 1 => args.first(),
        _ => None,
    }
}

fn is_nominal_owned_type(ty: &Type) -> bool {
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

fn is_supported_list(ty: &Type) -> bool {
    list_element_type(ty).is_some_and(|element| {
        matches!(element, Type::I64 | Type::Bool | Type::String)
            || is_nominal_owned_type(element)
            || is_supported_list(element)
            || is_supported_map(element)
    })
}

fn is_supported_recursive_list(ty: &Type) -> bool {
    list_element_type(ty).is_some_and(|element| {
        matches!(element, Type::I64 | Type::Bool | Type::String)
            || is_nominal_owned_type(element)
            || is_supported_recursive_list(element)
    })
}

fn list_elements_have_verified_struct_layout(ty: &Type, structs: &BTreeSet<String>) -> bool {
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

fn list_element_mangle(ty: &Type) -> Option<String> {
    type_mangle(list_element_type(ty)?)
}

fn list_storage_type(ty: &Type) -> Option<String> {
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

fn owned_list_type(ty: &Type) -> Option<String> {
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

fn list_view_type(ty: &Type) -> Option<String> {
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

fn is_option_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega { head, args, .. }
            if head == "Option" && args.as_slice() == [Type::I64]
    )
}

fn option_payload_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega { head, args, .. } if head == "Option" && args.len() == 1 => args.first(),
        _ => None,
    }
}

fn map_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega { head, args, .. } if head == "Map" && args.len() == 2 => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

fn map_key_type(ty: &Type) -> Option<&Type> {
    map_types(ty).map(|(key, _)| key)
}

fn map_value_type(ty: &Type) -> Option<&Type> {
    map_types(ty).map(|(_, value)| value)
}

fn supported_map_value(ty: &Type) -> bool {
    matches!(ty, Type::I64 | Type::Bool | Type::String)
        || is_supported_list(ty)
        || is_supported_map(ty)
}

fn supports_map_option_value(ty: &Type) -> bool {
    matches!(ty, Type::I64 | Type::Bool) || ty.is_resource()
}

fn is_supported_option(ty: &Type) -> bool {
    option_payload_type(ty).is_some_and(|payload| {
        *payload == Type::I64 || matches!(payload, Type::Bool) || supported_map_value(payload)
    })
}

fn is_supported_map(ty: &Type) -> bool {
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

fn result_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "Result" && args.len() == 2 => Some((&args[0], &args[1])),
        _ => None,
    }
}

fn is_error_type(ty: &Type) -> bool {
    matches!(ty, Type::Resource(name) if name == "Error")
        || matches!(ty, Type::Vega { head, args, .. } if head == "Error" && args.is_empty())
}

fn is_supported_result(ty: &Type) -> bool {
    result_types(ty).is_some_and(|(ok, error)| {
        result_component_supported(ok) && result_component_supported(error)
    })
}

fn result_component_supported(ty: &Type) -> bool {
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

fn type_mangle(ty: &Type) -> Option<String> {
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

fn option_type_name(payload: &Type) -> Option<String> {
    if *payload == Type::I64 {
        Some("lg_option_i64".into())
    } else {
        Some(format!("lg_option_{}", type_mangle(payload)?))
    }
}

fn option_type_name_for(ty: &Type) -> Option<String> {
    option_type_name(option_payload_type(ty)?)
}

fn map_mangle(ty: &Type) -> Option<String> {
    let (key, value) = map_types(ty)?;
    Some(format!("Map_{}_{}", type_mangle(key)?, type_mangle(value)?))
}

fn map_storage_type(ty: &Type) -> Option<String> {
    map_mangle(ty).map(|name| format!("lg_{name}"))
}

fn owned_map_type(ty: &Type) -> Option<String> {
    map_mangle(ty).map(|name| format!("lg_owned_{name}"))
}

fn c_type(ty: &Type, mode: Option<ParamMode>) -> Option<String> {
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

fn c_owned_type(ty: &Type, mode: Option<ParamMode>) -> Option<String> {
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

fn external_abi_type(ty: &Type, mode: ParamMode) -> Option<String> {
    if *ty == Type::String && mode == ParamMode::Read {
        Some("lg_str_view".into())
    } else {
        c_owned_type(ty, Some(mode))
    }
}

fn c_owned_drop(ty: &Type) -> Option<String> {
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

fn is_scalar_resource_type(ty: &Type) -> bool {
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

fn c_move_symbol(ty: &Type) -> Option<String> {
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

fn c_has_active_state(ty: &Type) -> bool {
    matches!(ty, Type::String)
        || is_supported_list(ty)
        || is_supported_map(ty)
        || option_payload_type(ty).is_some_and(|payload| *payload != Type::I64)
}

fn local_name(local: crate::verified_ir::LocalId) -> String {
    format!("local_{}", local.0)
}

fn layout_type_c(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Unit => Some("lg_unit".into()),
        LayoutType::Bool => Some("bool".into()),
        LayoutType::I8 => Some("int8_t".into()),
        LayoutType::I16 => Some("int16_t".into()),
        LayoutType::I32 => Some("int32_t".into()),
        LayoutType::I64 => Some("int64_t".into()),
        LayoutType::U8 => Some("uint8_t".into()),
        LayoutType::U16 => Some("uint16_t".into()),
        LayoutType::U32 => Some("uint32_t".into()),
        LayoutType::U64 => Some("uint64_t".into()),
        LayoutType::F32 => Some("float".into()),
        LayoutType::F64 => Some("double".into()),
        LayoutType::Char => Some("uint32_t".into()),
        LayoutType::String => Some("lg_owned_str".into()),
        LayoutType::Named { name, args } => {
            if name == "String" && args.is_empty() {
                Some("lg_owned_str".into())
            } else if name == "List" || name == "Map" {
                let ty = layout_type_resource_type(&LayoutType::Named {
                    name: name.clone(),
                    args: args.clone(),
                })?;
                c_owned_type(&ty, None)
            } else if args.is_empty() {
                Some(format!("lg_{}", ident(name)))
            } else {
                let mut suffixes = Vec::new();
                for arg in args {
                    suffixes.push(match arg {
                        LayoutType::String => "Str".into(),
                        LayoutType::Bool => "Bool".into(),
                        LayoutType::I64 => "Int".into(),
                        LayoutType::F64 => "Float".into(),
                        LayoutType::Named { name, args } if args.is_empty() => ident(name),
                        _ => return None,
                    });
                }
                Some(format!("lg_{}_{}", ident(name), suffixes.join("_")))
            }
        }
        LayoutType::Parameter(_) | LayoutType::View => None,
    }
}

fn layout_type_ffi_c(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::String => Some("lg_str".into()),
        LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
            Some("lg_str".into())
        }
        LayoutType::Named { name, args } => {
            let mut mangled = ident(name);
            for argument in args {
                mangled.push('_');
                mangled.push_str(&layout_type_mangle(argument)?);
            }
            Some(format!("lg_{mangled}"))
        }
        other => layout_type_c(other),
    }
}

fn layout_type_mangle(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Unit => Some("Unit".into()),
        LayoutType::Bool => Some("Bool".into()),
        LayoutType::I64 => Some("Int".into()),
        LayoutType::String => Some("Str".into()),
        LayoutType::Named { name, args } => {
            let mut result = ident(name);
            for argument in args {
                result.push('_');
                result.push_str(&layout_type_mangle(argument)?);
            }
            Some(result)
        }
        _ => None,
    }
}

fn layout_move_name(name: &str) -> String {
    format!("lg_move_{}", ident(name))
}

fn layout_drop_name(name: &str) -> String {
    format!("lg_drop_{}", ident(name))
}

fn collect_concrete_types(ty: &Type, output: &mut BTreeSet<Type>) {
    if let Type::Vega { head, args, .. } = ty {
        output.insert(ty.clone());
        for argument in args {
            collect_concrete_types(argument, output);
        }
        let _ = head;
    }
}

fn type_to_layout(ty: &Type) -> Option<crate::verified_ir::LayoutType> {
    use crate::verified_ir::LayoutType;
    match ty {
        Type::Unit => Some(LayoutType::Unit),
        Type::Bool => Some(LayoutType::Bool),
        Type::I64 => Some(LayoutType::I64),
        Type::String => Some(LayoutType::String),
        Type::Resource(name) => Some(LayoutType::Named {
            name: name.clone(),
            args: Vec::new(),
        }),
        Type::Vega { head, args, .. } => Some(LayoutType::Named {
            name: head.clone(),
            args: args
                .iter()
                .map(type_to_layout)
                .collect::<Option<Vec<_>>>()?,
        }),
        Type::F64 | Type::Function { .. } | Type::Unknown(_) | Type::AnyRead | Type::Ref { .. } => {
            None
        }
    }
}

fn substitute_layout_type(
    ty: &crate::verified_ir::LayoutType,
    substitutions: &HashMap<String, crate::verified_ir::LayoutType>,
) -> Option<crate::verified_ir::LayoutType> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Parameter(name) => substitutions.get(name).cloned(),
        LayoutType::Named { name, args } => Some(LayoutType::Named {
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| substitute_layout_type(argument, substitutions))
                .collect::<Option<Vec<_>>>()?,
        }),
        LayoutType::View => Some(LayoutType::View),
        _ => Some(ty.clone()),
    }
}

fn specialized_layouts(
    metadata: &crate::resource_ir::ResourceModuleMetadata,
    functions: &[ResourceSsaFunction],
) -> Result<Vec<crate::verified_ir::FrontendTypeLayout>> {
    use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField};
    let generic_layouts = metadata
        .layouts
        .iter()
        .filter(|layout| !layout.generic_params.is_empty())
        .map(|layout| (layout.name.clone(), layout))
        .collect::<HashMap<_, _>>();
    let mut concrete_types = BTreeSet::new();
    for function in functions {
        collect_concrete_types(&function.return_type, &mut concrete_types);
        for (_, local_ty, _) in &function.locals {
            collect_concrete_types(local_ty, &mut concrete_types);
        }
        for value in &function.values {
            collect_concrete_types(&value.ty, &mut concrete_types);
        }
    }
    let mut output = metadata
        .layouts
        .iter()
        .filter(|layout| layout.generic_params.is_empty())
        .map(resource_layout_to_frontend)
        .collect::<Vec<_>>();
    let generic_layouts = generic_layouts
        .into_iter()
        .map(|(name, layout)| (name, resource_layout_to_frontend(layout)))
        .collect::<HashMap<_, _>>();
    let mut emitted_names = output
        .iter()
        .map(|layout| layout.name.clone())
        .collect::<BTreeSet<_>>();
    for ty in concrete_types {
        let Type::Vega { head, args, .. } = &ty else {
            continue;
        };
        let Some(layout) = generic_layouts.get(head) else {
            continue;
        };
        if layout.generic_params.len() != args.len() {
            return Err(err(
                "<layouts>",
                format!(
                    "{} espera {} argumentos genéricos, recibió {}",
                    head,
                    layout.generic_params.len(),
                    args.len()
                ),
            ));
        }
        let name = type_mangle(&ty)
            .ok_or_else(|| err("<layouts>", format!("sin nombre C para {:?}", ty)))?;
        if !emitted_names.insert(name.clone()) {
            continue;
        }
        let substitutions = layout
            .generic_params
            .iter()
            .zip(args)
            .map(|(parameter, argument)| {
                type_to_layout(argument).map(|layout| (parameter.name.clone(), layout))
            })
            .collect::<Option<HashMap<_, _>>>()
            .ok_or_else(|| {
                err(
                    "<layouts>",
                    format!("tipo no representable al especializar {}", name),
                )
            })?;
        let kind = match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => FrontendTypeLayoutKind::Struct {
                fields: fields
                    .iter()
                    .map(|field| {
                        Some(LayoutField {
                            name: field.name.clone(),
                            ty: substitute_layout_type(&field.ty, &substitutions)?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| err("<layouts>", format!("campo no concretado en {}", name)))?,
            },
            FrontendTypeLayoutKind::Enum { variants } => FrontendTypeLayoutKind::Enum {
                variants: variants
                    .iter()
                    .map(|variant| {
                        Some(crate::verified_ir::LayoutVariant {
                            name: variant.name.clone(),
                            fields: variant
                                .fields
                                .iter()
                                .map(|field| {
                                    Some(LayoutField {
                                        name: field.name.clone(),
                                        ty: substitute_layout_type(&field.ty, &substitutions)?,
                                    })
                                })
                                .collect::<Option<Vec<_>>>()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        err("<layouts>", format!("variante no concretada en {}", name))
                    })?,
            },
            FrontendTypeLayoutKind::Opaque { destructor } => FrontendTypeLayoutKind::Opaque {
                destructor: destructor.clone(),
            },
        };
        output.push(FrontendTypeLayout {
            name,
            generic_params: Vec::new(),
            derives_copy: layout.derives_copy,
            kind,
        });
    }
    output.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(output)
}

fn resource_layout_to_frontend(
    layout: &crate::resource_ir::ResourceTypeLayout,
) -> crate::verified_ir::FrontendTypeLayout {
    use crate::resource_ir::ResourceTypeLayoutKind as ResourceKind;
    use crate::verified_ir::FrontendTypeLayoutKind as FrontendKind;
    let kind = match &layout.kind {
        ResourceKind::Struct { fields } => FrontendKind::Struct {
            fields: fields.clone(),
        },
        ResourceKind::Enum { variants } => FrontendKind::Enum {
            variants: variants.clone(),
        },
        ResourceKind::Opaque { destructor } => FrontendKind::Opaque {
            destructor: destructor.clone(),
        },
    };
    crate::verified_ir::FrontendTypeLayout {
        name: layout.name.clone(),
        generic_params: layout.generic_params.clone(),
        derives_copy: layout.derives_copy,
        kind,
    }
}

fn emit_opaque_layouts(layouts: &[crate::verified_ir::FrontendTypeLayout]) -> Result<String> {
    use crate::verified_ir::{DestructorContract, FrontendTypeLayoutKind};
    let mut output = String::new();
    let mut ordered_layouts = Vec::with_capacity(layouts.len());
    let mut remaining = layouts.iter().collect::<Vec<_>>();
    let mut complete_names = BTreeSet::new();
    while !remaining.is_empty() {
        let next = remaining.iter().position(|layout| {
            let FrontendTypeLayoutKind::Struct { fields } = &layout.kind else {
                return true;
            };
            fields.iter().all(|field| match &field.ty {
                crate::verified_ir::LayoutType::Named { name, args }
                    if args.is_empty()
                        && layouts.iter().any(|candidate| {
                            candidate.name == *name
                                && matches!(candidate.kind, FrontendTypeLayoutKind::Struct { .. })
                        }) =>
                {
                    complete_names.contains(name)
                }
                _ => true,
            })
        });
        let Some(index) = next else {
            return Err(err(
                "<layouts>",
                "layouts C recursivos por valor sin orden topológico verificable",
            ));
        };
        let layout = remaining.remove(index);
        complete_names.insert(layout.name.clone());
        ordered_layouts.push(layout);
    }
    for layout in &ordered_layouts {
        if matches!(
            layout.name.as_str(),
            "Error" | "Listener" | "Conn" | "String"
        ) {
            continue;
        }
        let name = ident(&layout.name);
        let cty = format!("lg_{}", name);
        output.push_str(&format!("typedef struct {} {};\n", cty, cty));
    }
    for layout in &ordered_layouts {
        if matches!(
            layout.name.as_str(),
            "Error" | "Listener" | "Conn" | "String"
        ) {
            continue;
        }
        let name = ident(&layout.name);
        let cty = format!("lg_{}", name);
        match &layout.kind {
            FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::C { symbol },
            } => {
                output.push_str(&format!("struct {} {{ void *ptr; }};\n", cty));
                output.push_str(&format!("extern void {}(void *);\n", symbol));
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL || source->ptr == NULL) lg_panic(\"move de handle opaco inactivo\"); {} moved = *source; source->ptr = NULL; return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
                output.push_str(&format!(
                    "static inline void {}({} *v) {{ if (v != NULL) lg_runtime_drop_external(&v->ptr, {}); }}\n",
                    layout_drop_name(&layout.name), cty, symbol
                ));
            }
            FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::RustNative { type_path },
            } => {
                return Err(err(
                    "<layouts>",
                    format!(
                        "el backend C no puede destruir el tipo Rust nativo '{}'",
                        type_path
                    ),
                ));
            }
            FrontendTypeLayoutKind::Struct { fields } => {
                output.push_str(&format!("struct {} {{\n", cty));
                for field in fields {
                    let field_type = (if layout.name.contains('.') {
                        layout_type_ffi_c(&field.ty)
                    } else {
                        layout_type_c(&field.ty)
                    })
                    .ok_or_else(|| {
                        err(
                            "<layouts>",
                            format!(
                                "tipo de campo C no soportado: {}.{}: {:?}",
                                layout.name, field.name, field.ty
                            ),
                        )
                    })?;
                    output.push_str(&format!("    {} f_{};\n", field_type, ident(&field.name)));
                }
                output.push_str("};\n");
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL) lg_panic(\"move de struct nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                for (index, variant) in variants.iter().enumerate() {
                    output.push_str(&format!(
                        "enum {{ lg_{}_T_{} = {} }};\n",
                        name,
                        ident(&variant.name),
                        index
                    ));
                }
                output.push_str(&format!("struct {} {{ int tag; union {{\n", cty));
                for variant in variants {
                    output.push_str("    struct {\n");
                    if variant.fields.is_empty() {
                        output.push_str("        uint8_t _empty;\n");
                    }
                    for (index, field) in variant.fields.iter().enumerate() {
                        let field_type = layout_type_c(&field.ty).ok_or_else(|| {
                            err(
                                "<layouts>",
                                format!(
                                    "tipo de campo C no soportado: {}.{}: {:?}",
                                    layout.name, field.name, field.ty
                                ),
                            )
                        })?;
                        output.push_str(&format!("        {} f{};\n", field_type, index));
                    }
                    output.push_str(&format!("    }} {};\n", ident(&variant.name)));
                }
                output.push_str("} as;\n};\n");
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL) lg_panic(\"move de enum nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); source->tag = -1; return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
            }
        }
    }
    for layout in layouts {
        if matches!(
            &layout.kind,
            FrontendTypeLayoutKind::Struct { .. } | FrontendTypeLayoutKind::Enum { .. }
        ) {
            output.push_str(&format!(
                "static inline void {}(lg_{} *value);\n",
                layout_drop_name(&layout.name),
                ident(&layout.name)
            ));
        }
    }
    Ok(output)
}

/// Converts a verified layout field into the concrete Resource SSA type.
fn layout_type_resource_type(ty: &crate::verified_ir::LayoutType) -> Option<Type> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Unit => Some(Type::Unit),
        LayoutType::Bool => Some(Type::Bool),
        LayoutType::I64 => Some(Type::I64),
        LayoutType::String => Some(Type::String),
        LayoutType::Named { name, args } => Some(Type::Vega {
            head: name.clone(),
            args: args
                .iter()
                .map(layout_type_resource_type)
                .collect::<Option<Vec<_>>>()?,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        }),
        LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64
        | LayoutType::F32
        | LayoutType::F64
        | LayoutType::Char => Some(Type::Unit),
        LayoutType::Parameter(_) | LayoutType::View => None,
    }
}

/// Emits recursive Drop glue after collection helpers have been generated.
fn emit_layout_drop_glue(layouts: &[crate::verified_ir::FrontendTypeLayout]) -> Result<String> {
    use crate::verified_ir::FrontendTypeLayoutKind;
    let mut output = String::new();

    for layout in layouts {
        if matches!(&layout.kind, FrontendTypeLayoutKind::Opaque { .. })
            || matches!(
                layout.name.as_str(),
                "Error" | "Listener" | "Conn" | "String"
            )
        {
            continue;
        }
        output.push_str(&format!(
            "static inline void {}(lg_{} *value);\n",
            layout_drop_name(&layout.name),
            ident(&layout.name)
        ));
    }

    for layout in layouts {
        if matches!(&layout.kind, FrontendTypeLayoutKind::Opaque { .. })
            || matches!(
                layout.name.as_str(),
                "Error" | "Listener" | "Conn" | "String"
            )
        {
            continue;
        }
        let cty = format!("lg_{}", ident(&layout.name));
        match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => {
                // Make the owner slot inert before running any user/resource
                // destructor. This gives struct Drop the same at-most-once
                // property as enum Drop and makes already-moved fields safe:
                // a moved field is zeroed by its move operation and the
                // remaining live fields are transferred to this private copy.
                output.push_str(&format!(
                    "static inline void {}({} *value) {{\n    if (value == NULL) return;\n    {} remaining = *value;\n    memset(value, 0, sizeof(*value));\n",
                    layout_drop_name(&layout.name),
                    cty,
                    cty
                ));
                output.push_str("    (void)remaining;\n");
                for field in fields.iter().rev() {
                    let field_ty = layout_type_resource_type(&field.ty).ok_or_else(|| {
                        err(
                            "<layouts>",
                            format!(
                                "no se puede verificar Drop de {}.{}: {:?}",
                                layout.name, field.name, field.ty
                            ),
                        )
                    })?;
                    if is_external_layout_name(&layout.name) && field_ty == Type::String {
                        output.push_str(&format!(
                            "    lg_drop_str(&remaining.f_{});\n",
                            ident(&field.name)
                        ));
                    } else if let Some(drop_fn) = c_owned_drop(&field_ty) {
                        output.push_str(&format!(
                            "    {}(&remaining.f_{});\n",
                            drop_fn,
                            ident(&field.name)
                        ));
                    } else if field_ty.is_resource() && !is_scalar_resource_type(&field_ty) {
                        return Err(err(
                            "<layouts>",
                            format!(
                                "campo propietario sin Drop glue: {}.{} ({:?})",
                                layout.name, field.name, field.ty
                            ),
                        ));
                    }
                }
                output.push_str("}\n");
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                output.push_str(&format!(
                    "static inline void {}({} *value) {{\n    if (value == NULL || value->tag == -1) return;\n    int tag = value->tag;\n    value->tag = -1;\n    switch (tag) {{\n",
                    layout_drop_name(&layout.name),
                    cty
                ));
                for variant in variants {
                    output.push_str(&format!(
                        "        case lg_{}_T_{}:\n",
                        ident(&layout.name),
                        ident(&variant.name)
                    ));
                    for (field_index, field) in variant.fields.iter().enumerate().rev() {
                        let field_ty = layout_type_resource_type(&field.ty).ok_or_else(|| {
                            err(
                                "<layouts>",
                                format!(
                                    "no se puede verificar Drop de {}::{}.{}: {:?}",
                                    layout.name, variant.name, field.name, field.ty
                                ),
                            )
                        })?;
                        if let Some(drop_fn) = c_owned_drop(&field_ty) {
                            output.push_str(&format!(
                                "            {}(&value->as.{}.f{});\n",
                                drop_fn,
                                ident(&variant.name),
                                field_index
                            ));
                        } else if field_ty.is_resource() && !is_scalar_resource_type(&field_ty) {
                            return Err(err(
                                "<layouts>",
                                format!(
                                    "campo propietario sin Drop glue: {}::{}.{} ({:?})",
                                    layout.name, variant.name, field.name, field.ty
                                ),
                            ));
                        }
                    }
                    output.push_str("            break;\n");
                }
                output.push_str(
                    "        default: lg_panic(\"tag enum inválido durante Drop\");\n    }\n}\n",
                );
            }
            FrontendTypeLayoutKind::Opaque { .. } => unreachable!(),
        }
    }
    Ok(output)
}

fn emit_result_helpers(resources: &ResourceSsaModule) -> Result<String> {
    let mut results = BTreeSet::new();
    let mut collect = |ty: &Type| {
        if is_supported_result(ty) {
            results.insert(ty.clone());
        }
    };
    for function in &resources.functions {
        collect(&function.return_type);
        for (_, local_ty, _) in &function.locals {
            collect(local_ty);
        }
        for value in &function.values {
            collect(&value.ty);
        }
    }
    if results.is_empty() {
        return Ok(String::new());
    }

    let mut output = String::from(
        "static inline lg_Error lg_move_Error(lg_Error *source) { if (source == NULL) lg_panic(\"move Error nulo\"); lg_str_validate(source->msg); lg_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }\n",
    );
    for ty in results {
        let (ok, error) = result_types(&ty).expect("collected Result type");
        let name = format!("lg_{}", type_mangle(&ty).expect("supported Result mangle"));
        let ok_type = c_owned_type(ok, None)
            .ok_or_else(|| err("<Result>", format!("payload Ok sin C: {:?}", ok)))?;
        let error_type = c_owned_type(error, None)
            .ok_or_else(|| err("<Result>", format!("payload Err sin C: {:?}", error)))?;
        output.push_str(&format!(
            "typedef struct {{ bool ok; union {{ {} ok_v; {} err_v; }} as; }} {};\n",
            ok_type, error_type, name
        ));
        output.push_str(&format!(
            "static inline {} lg_move_{}({} *source) {{ if (source == NULL) lg_panic(\"move Result nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); return moved; }}\n",
            name,
            type_mangle(&ty).expect("supported Result mangle"),
            name,
            name
        ));
        let mut drop_ok = String::new();
        if let Some(drop) = c_owned_drop(ok) {
            drop_ok = format!("{}(&value->as.ok_v);", drop);
        }
        let drop_error = c_owned_drop(error)
            .map(|drop| format!("{}(&value->as.err_v);", drop))
            .unwrap_or_default();
        output.push_str(&format!(
            "static inline void lg_drop_{}({} *value) {{ if (value == NULL) return; if (value->ok) {{ {} }} else {{ {} }} memset(value, 0, sizeof(*value)); }}\n",
            type_mangle(&ty).expect("supported Result mangle"),
            name,
            drop_ok,
            drop_error
        ));
    }
    Ok(output)
}

fn emit_net_runtime_helpers(resources: &ResourceSsaModule) -> String {
    let calls = resources
        .functions
        .iter()
        .flat_map(|function| &function.values);
    let needs_net = calls.clone().any(|value| {
        matches!(
            &value.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { name, .. }, ..
            } if matches!(name.as_str(), "accept" | "read_request" | "respond")
        ) || matches!(
            &value.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Named(name), ..
            } if matches!(name.as_str(), "net.listen" | "net::listen")
        )
    });
    if !needs_net {
        return String::new();
    }
    let needs_owned_runtime_str = resources
        .functions
        .iter()
        .flat_map(|function| &function.values)
        .any(|value| {
            matches!(
                &value.kind,
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Method { name, .. }, ..
                } if name == "read_request"
            )
        });
    let mut output = String::from(
        "static inline lg_Listener lg_move_Listener(lg_Listener *source) { if (source == NULL || source->fd < 0) lg_panic(\"move de Listener inactivo\"); lg_Listener moved = *source; source->fd = -1; return moved; }\nstatic inline lg_Conn lg_move_Conn(lg_Conn *source) { if (source == NULL || source->fd < 0) lg_panic(\"move de Conn inactiva\"); lg_Conn moved = *source; source->fd = -1; return moved; }\n",
    );
    if needs_owned_runtime_str {
        output.push_str("static inline lg_owned_str lg_owned_str_from_runtime(lg_str value) { lg_owner_id owner = lg_dynamic_owner_id_next(); return lg_owned_str_init(value, owner.function, owner.index, owner.kind); }\n");
    }
    output
}

fn emit_external_prototypes(resources: &ResourceSsaModule) -> Result<String> {
    let mut signatures = BTreeMap::<String, String>::new();
    for function in &resources.functions {
        for expression in &function.values {
            let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Named(name),
                arguments,
                argument_modes,
                expected_argument_types,
                ..
            } = &expression.kind
            else {
                continue;
            };
            if !resources.metadata.external_calls.contains(name)
                || matches!(
                    name.as_str(),
                    "fs.exists"
                        | "fs.read_to_string"
                        | "fs.write"
                        | "fs::exists"
                        | "fs::read_to_string"
                        | "fs::write"
                )
            {
                continue;
            }
            if arguments.len() != expected_argument_types.len()
                || arguments.len() != argument_modes.len()
            {
                return Err(err(
                    &function.name,
                    format!("firma externa incompleta para {}", name),
                ));
            }
            let mut params = Vec::new();
            for (ty, mode) in expected_argument_types.iter().zip(argument_modes) {
                let cty = external_abi_type(ty, *mode).ok_or_else(|| {
                    err(
                        &function.name,
                        format!("tipo de parámetro externo no soportado: {:?}", ty),
                    )
                })?;
                params.push(cty);
            }
            let ret = c_owned_type(&expression.ty, None).ok_or_else(|| {
                err(
                    &function.name,
                    format!("retorno externo no soportado: {:?}", expression.ty),
                )
            })?;
            let specialized = external_generic_symbol(
                &resources.metadata.external_generics,
                name,
                expected_argument_types,
                &expression.ty,
            );
            if resources
                .metadata
                .external_generics
                .iter()
                .any(|declaration| declaration.name == *name)
                && specialized.is_none()
            {
                return Err(err(
                    &function.name,
                    format!(
                        "no se pudo derivar una especialización C verificada para {}",
                        name
                    ),
                ));
            }
            let symbol = specialized.unwrap_or_else(|| external_symbol(name));
            let signature = format!(
                "extern {} {}({});\n",
                ret,
                symbol,
                if params.is_empty() {
                    "void".into()
                } else {
                    params.join(", ")
                }
            );
            if let Some(previous) = signatures.insert(symbol.clone(), signature.clone()) {
                if previous != signature {
                    return Err(err(
                        &function.name,
                        format!("firmas externas incompatibles para {}", name),
                    ));
                }
            }
        }
    }
    for function in &resources.functions {
        for expression in &function.values {
            let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                arguments,
                receiver_mode: Some(receiver_mode),
                argument_modes,
                expected_argument_types,
            } = &expression.kind
            else {
                continue;
            };
            let receiver_type = &function
                .values
                .iter()
                .find(|value| value.id == *receiver)
                .ok_or_else(|| err(&function.name, "receptor externo inexistente"))?
                .ty;
            let Some(external_name) =
                external_method_name(&resources.metadata.external_calls, receiver_type, name)
            else {
                continue;
            };
            if !is_nominal_owned_type(receiver_type)
                || arguments.len() != expected_argument_types.len()
                || arguments.len() != argument_modes.len()
            {
                return Err(err(
                    &function.name,
                    format!("firma externa de método inválida: {}", external_name),
                ));
            }
            let receiver_c = c_owned_type(receiver_type, None)
                .ok_or_else(|| err(&function.name, "handle externo sin tipo C"))?;
            let mut params = vec![if *receiver_mode == ParamMode::Mut {
                format!("{} *", receiver_c)
            } else {
                receiver_c
            }];
            for (ty, mode) in expected_argument_types.iter().zip(argument_modes) {
                let cty = if is_nominal_owned_type(ty) {
                    c_owned_type(ty, None)
                } else {
                    external_abi_type(ty, *mode)
                }
                .ok_or_else(|| {
                    err(
                        &function.name,
                        format!("parámetro de método externo no soportado: {:?}", ty),
                    )
                })?;
                params.push(if *mode == ParamMode::Mut {
                    format!("{} *", cty)
                } else {
                    cty
                });
            }
            let ret = c_owned_type(&expression.ty, None)
                .ok_or_else(|| err(&function.name, "retorno de método externo no soportado"))?;
            let symbol = external_symbol(&external_name);
            let signature = format!("extern {} {}({});\n", ret, symbol, params.join(", "));
            if let Some(previous) = signatures.insert(symbol.clone(), signature.clone()) {
                if previous != signature {
                    return Err(err(
                        &function.name,
                        format!("firmas externas incompatibles para {}", external_name),
                    ));
                }
            }
        }
    }
    Ok(signatures.into_values().collect())
}

fn map_value_drop(ty: &Type) -> String {
    if *ty == Type::String {
        return "lg_owned_str_drop(value);".into();
    }
    c_owned_drop(ty)
        .map(|drop| format!("{drop}(value);"))
        .unwrap_or_else(|| "(void)value;".into())
}

fn map_value_clone(ty: &Type, value: &str) -> Option<String> {
    match ty {
        Type::I64 | Type::Bool => Some(format!("return {value};")),
        Type::String => Some(format!("return lg_owned_str_clone_dynamic(&{value});")),
        ty if is_list_i64(ty) => Some(format!(
            "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
             return lg_owned_list_i64_init(lg_list_i64_clone(lg_owned_list_i64_borrow(&{value})), owner.function, owner.index, owner.kind);"
        )),
        ty if is_list_string(ty) => Some(format!(
            "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
             return lg_owned_list_owned_str_init(lg_list_owned_str_clone_dynamic(lg_owned_list_owned_str_borrow(&{value})), owner.function, owner.index, owner.kind);"
        )),
        ty if is_supported_list(ty) => {
            let storage = list_storage_type(ty)?;
            let owned = owned_list_type(ty)?;
            Some(format!(
                "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
                 return {owned}_init({storage}_clone({owned}_borrow(&{value})), owner.function, owner.index, owner.kind);"
            ))
        }
        ty if is_supported_map(ty) => {
            let mangle = map_mangle(ty)?;
            Some(format!(
                "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
                 return lg_owned_{mangle}_init(lg_clone_{mangle}({value}.value), owner.function, owner.index, owner.kind);"
            ))
        }
        _ => None,
    }
}

fn list_storage_type_for_element(element: &Type) -> Option<String> {
    if *element == Type::I64 {
        Some("lg_list_i64".into())
    } else if *element == Type::String {
        Some("lg_list_owned_str".into())
    } else {
        Some(format!("lg_list_{}", type_mangle(element)?))
    }
}

fn list_element_validation(ty: &Type, value: &str) -> String {
    let validation = if *ty == Type::String {
        Some(format!("lg_owned_str_validate(&{value});"))
    } else if is_supported_map(ty) {
        map_mangle(ty).map(|name| format!("lg_owned_{name}_validate(&{value});"))
    } else if is_supported_list(ty) {
        owned_list_type(ty).map(|name| format!("{name}_validate(&{value});"))
    } else {
        None
    };
    validation.unwrap_or_default()
}

fn emit_owned_list_instance(element: &Type) -> String {
    if matches!(element, Type::I64 | Type::String) {
        return String::new();
    }
    let Some(suffix) = type_mangle(element) else {
        return String::new();
    };
    let Some(element_c) = c_owned_type(element, None) else {
        return String::new();
    };
    let Some(clone_body) = map_value_clone(element, "value").or_else(|| {
        is_nominal_owned_type(element).then(|| {
            format!(
                "(void)value; lg_panic(\"clonación de tipo propietario no soportada\"); return ({element_c}){{ 0 }};"
            )
        })
    }) else {
        return String::new();
    };
    let Some(storage_drop) = c_owned_drop(element) else {
        if !matches!(element, Type::Bool) {
            return String::new();
        }
        return emit_owned_list_instance_body(
            element,
            &suffix,
            &element_c,
            &clone_body,
            "(void)list->ptr[i];",
        );
    };
    emit_owned_list_instance_body(
        element,
        &suffix,
        &element_c,
        &clone_body,
        &format!("{storage_drop}(&list->ptr[i]);"),
    )
}

fn emit_owned_list_instance_body(
    element: &Type,
    suffix: &str,
    element_c: &str,
    clone_body: &str,
    element_drop: &str,
) -> String {
    let list = format!("lg_list_{suffix}");
    let view = format!("{list}_view");
    let owned = format!("lg_owned_list_{suffix}");
    let validate_element = list_element_validation(element, "list->ptr[i]");
    let validate_value = list_element_validation(element, "value");
    let clone_element = format!("{list}_clone_element");
    format!(
        "typedef struct {{ {element_c} *ptr; uint64_t *ids; int64_t len; int64_t cap; }} {list};\n\
         typedef struct {{ const {element_c} *ptr; int64_t len; }} {view};\n\
         /* Validacion estructural O(1); los slots se validan al consumirlos. */\n\
         static inline void {list}_validate(const {list} *list) {{\n\
             if (list == NULL || list->len < 0 || list->cap < 0 || list->len > list->cap) lg_panic(\"estado {list} invalido\");\n\
             if (list->cap == 0) {{ if (list->len != 0 || list->ptr != NULL || list->ids != NULL) lg_panic(\"buffer {list} invalido\"); return; }}\n\
             if (list->ptr == NULL || list->ids == NULL) lg_panic(\"buffer {list} ausente\");\n\
             /* Los slots se comprueban al consumirlos, no en cada push/reserve. */\n\
         }}\n\
         static inline void {list}_view_validate({view} view) {{ if (view.len < 0 || (view.len > 0 && view.ptr == NULL)) lg_panic(\"vista {list} invalida\"); }}\n\
         static inline bool {list}_reserve({list} *l, int64_t requested) {{\n\
             {list}_validate(l);\n\
             if (requested < 0) lg_panic(\"capacidad {list} fuera de rango\");\n\
             if (requested <= l->cap) return true;\n\
             int64_t capacity = l->cap > 0 ? l->cap : 4;\n\
             while (capacity < requested) {{ if (capacity > INT64_MAX / 2) {{ capacity = requested; break; }} capacity *= 2; }}\n\
             if ((uint64_t)capacity > SIZE_MAX / sizeof({element_c}) || (uint64_t)capacity > SIZE_MAX / sizeof(uint64_t)) lg_panic(\"tamaño {list} fuera de rango\");\n\
             {element_c} *values = lg_runtime_realloc(l->ptr, (size_t)capacity * sizeof({element_c}));\n\
             l->ptr = values;\n\
             uint64_t *ids = lg_try_alloc((size_t)capacity * sizeof(uint64_t));\n\
             if (ids == NULL) return false;\n\
             if (l->len > 0) memcpy(ids, l->ids, (size_t)l->len * sizeof(uint64_t));\n\
             lg_runtime_free(l->ids);\n\
             l->ids = ids; l->cap = capacity; return true;\n\
         }}\n\
         static inline void {list}_push({list} *list, {element_c} value) {{\n\
             {list}_validate(list);\n\
             {validate_value}\n\
             if (list->len == INT64_MAX || !{list}_reserve(list, list->len + 1)) lg_panic(\"sin memoria para {list}\");\n\
             list->ptr[list->len] = value; list->ids[list->len] = lg_dynamic_id_next(); list->len++;\n\
         }}\n\
         static inline {element_c} {clone_element}({element_c} value) {{ {clone_body} }}\n\
         static inline {list} {list}_clone({view} source) {{\n\
             {list}_view_validate(source); {list} result = {{ 0 }};\n\
             for (int64_t i = 0; i < source.len; i++) {list}_push(&result, {clone_element}(source.ptr[i]));\n\
             return result;\n\
         }}\n\
         static inline {list} {list}_new(int64_t capacity) {{\n\
             if (capacity < 0) lg_panic(\"capacidad {list} negativa\");\n\
             {list} result = {{ 0 }};\n\
             if (!{list}_reserve(&result, capacity)) lg_panic(\"sin memoria para {list}\");\n\
             return result;\n\
         }}\n\
         static inline void {list}_clear({list} *list) {{\n\
             {list}_validate(list);\n\
             for (int64_t i = list->len; i-- > 0;) {{ {validate_element} lg_runtime_retire_id(&list->ids[i]); {element_drop} }}\n\
             list->len = 0;\n\
         }}\n\
         static inline void {list}_drop({list} *list) {{\n\
             {list}_validate(list);\n\
             for (int64_t i = list->len; i-- > 0;) {{ {validate_element} lg_runtime_retire_id(&list->ids[i]); {element_drop} }}\n\
             lg_runtime_release_list_storage(list->ptr, list->ids); *list = ({list}){{ 0 }};\n\
         }}\n\
         static inline void lg_drop_List_{suffix}({list} *v) {{ {list}_drop(v); }}\n\
         typedef struct {{ {list} value; lg_owner_id owner; uint8_t active; }} {owned};\n\
         static inline void {owned}_validate(const {owned} *source) {{\n\
             if (source == NULL || source->active > 1) lg_panic(\"estado {owned} invalido\");\n\
             if (source->active) {list}_validate(&source->value);\n\
             else if (source->value.ptr != NULL || source->value.ids != NULL || source->value.len != 0 || source->value.cap != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic(\"{owned} inactivo conserva almacenamiento u OwnerId\");\n\
         }}\n\
         static inline {owned} {owned}_init({list} value, uint32_t function, uint32_t index, uint32_t kind) {{ {list}_validate(&value); return ({owned}){{ .value = value, .owner = {{ function, index, kind }}, .active = 1 }}; }}\n\
         static inline {owned} {owned}_move({owned} *source) {{ {owned}_validate(source); if (!source->active) lg_panic(\"transferencia de {owned} inactivo\"); {owned} moved = *source; *source = ({owned}){{ 0 }}; return moved; }}\n\
         static inline {view} {owned}_borrow(const {owned} *source) {{ {owned}_validate(source); if (!source->active) lg_panic(\"prestamo de {owned} inactivo\"); return ({view}){{ .ptr = source->value.ptr, .len = source->value.len }}; }}\n\
         static inline {list} *{owned}_mut({owned} *source) {{ {owned}_validate(source); if (!source->active) lg_panic(\"mutacion de {owned} inactivo\"); return &source->value; }}\n\
         static inline void {owned}_drop({owned} *source) {{ {owned}_validate(source); if (source->active) {{ lg_drop_List_{suffix}(&source->value); source->owner = (lg_owner_id){{ 0, 0, 0 }}; source->active = 0; }} }}\n\
         "
    )
}

fn emit_list_helpers_for_type(ty: &Type, seen: &mut BTreeSet<Type>, output: &mut String) {
    if let Some(element) = list_element_type(ty) {
        emit_list_helpers_for_type(element, seen, output);
        if is_supported_list(ty) && seen.insert(element.clone()) {
            output.push_str(&emit_owned_list_instance(element));
        }
    } else if let Some((key, value)) = map_types(ty) {
        emit_list_helpers_for_type(key, seen, output);
        emit_list_helpers_for_type(value, seen, output);
    }
}

fn emit_option_declaration(payload: &Type) -> Option<String> {
    if *payload == Type::I64 {
        return None;
    }
    let name = option_type_name(payload)?;
    let value = c_owned_type(payload, None)?;
    Some(format!(
        "typedef struct {{ bool is_some; {value} value; lg_owner_id owner; uint8_t active; }} {name};\n"
    ))
}

fn emit_option_helpers(payload: &Type) -> Option<String> {
    if *payload == Type::I64 {
        return None;
    }
    let name = option_type_name(payload)?;
    let value = c_owned_type(payload, None)?;
    let drop_value = c_owned_drop(payload)
        .map(|drop| format!("{drop}(&source->value);"))
        .unwrap_or_else(|| "(void)source->value;".into());
    let unwrap_value = c_move_symbol(payload)
        .map(|movement| format!("{movement}(&source->value)"))
        .unwrap_or_else(|| "source->value".into());
    Some(format!(
        "static inline {name} {name}_move({name} *source) {{\n\
             if (source == NULL || source->active != 1) lg_panic(\"transferencia de Option inactivo\");\n\
             {name} moved = *source;\n\
             *source = ({name}){{ 0 }};\n\
             return moved;\n\
         }}\n\
         static inline void lg_drop_Option_{}({name} *source) {{\n\
             if (source == NULL || source->active > 1) lg_panic(\"estado Option invalido\");\n\
             if (source->active) {{\n\
                 if (source->is_some) {drop_value}\n\
                 *source = ({name}){{ 0 }};\n\
             }}\n\
         }}\n\
         static inline {value} {name}_unwrap({name} *source) {{\n\
             if (source == NULL || source->active != 1 || !source->is_some) lg_panic(\"unwrap sobre None\");\n\
             {value} result = {unwrap_value};\n\
             source->is_some = false;\n\
             return result;\n\
         }}\n",
        type_mangle(payload)?
    ))
}

fn emit_map_instance(ty: &Type) -> String {
    let Some(mangle) = map_mangle(ty) else {
        return String::new();
    };
    let name = format!("lg_{mangle}");
    let (key_ty, value_ty) = map_types(ty).expect("supported Map has two arguments");
    let key = c_owned_type(key_ty, None).expect("supported key type has a C representation");
    let value = c_owned_type(value_ty, None).expect("supported value type has a C representation");
    let (key_view, key_view_body, hash, eq, drop_key, clone_key) = match key_ty {
        Type::I64 => (
            "int64_t",
            "return key;",
            "return lg_hash_int(key);",
            "return left == right;",
            "(void)key;",
            "return key;",
        ),
        Type::String => (
            "lg_str",
            "return lg_owned_str_borrow(&key);",
            "return lg_hash_str(key);",
            "return lg_str_eq(lg_owned_str_borrow(&left), right);",
            "lg_owned_str_drop(key);",
            "return lg_owned_str_clone_dynamic(&key);",
        ),
        _ => return String::new(),
    };
    let key_list =
        list_storage_type_for_element(key_ty).expect("supported Map key has a List representation");
    let option_type = option_type_name(value_ty).expect("supported Map value has Option type");
    let option_active_init = if *value_ty == Type::I64 {
        ""
    } else {
        "r.active = 1;"
    };
    let (value_drop, value_clone) = (
        map_value_drop(value_ty),
        map_value_clone(value_ty, "value").expect("supported Map value has clone semantics"),
    );
    let value_list = list_storage_type_for_element(value_ty)
        .expect("supported Map value has a List representation");
    let values_impl = format!(
        "static inline {value_list} {name}_values({name} m) {{\n\
         {name}_validate(&m);\n\
         {value_list} r = {{ 0 }};\n\
         for (int64_t i = 0; i < m.n; i++) {{\n\
             if (m.ents[i].live) {value_list}_push(&r, {name}_clonev(m.ents[i].val));\n\
         }}\n\
         return r;\n\
         }}\n"
    );
    let mut output = format!(
        "static inline {key_view} {name}_key_view({key} key) {{ {key_view_body} }}\n\
         static inline uint64_t {name}_hash({key_view} key) {{ {hash} }}\n\
         static inline bool {name}_eq({key} left, {key_view} right) {{ {eq} }}\n\
         static inline void {name}_dropk({key} *key) {{ {drop_key} }}\n\
         static inline {key} {name}_clonek({key} key) {{ {clone_key} }}\n\
         static inline void {name}_dropv({value} *value) {{ {value_drop} }}\n\
         static inline {value} {name}_clonev({value} value) {{ {value_clone} }}\n\
         "
    );
    output.push_str(
        &MAP_TEMPLATE
            .replace("@N@", &name)
            .replace("@M@", &mangle)
            .replace("@K@", &key)
            .replace("@KV@", key_view)
            .replace("@V@", &value)
            .replace("@OPT@", &option_type)
            .replace("@OPT_ACTIVE_INIT@", option_active_init)
            .replace("@LK@", &key_list)
            .replace("@VALUES_IMPL@", &values_impl),
    );
    output.push_str(&format!(
        "\ntypedef struct {{ {name} value; lg_owner_id owner; uint8_t active; }} lg_owned_{mangle};\n\
         static inline void lg_owned_{mangle}_validate(const lg_owned_{mangle} *source) {{\n\
             if (source == NULL || source->active > 1) lg_panic(\"estado de Map propietario invalido\");\n\
             if (source->active) {name}_validate(&source->value);\n\
             else if (source->value.ents != NULL || source->value.idx != NULL || source->value.n != 0 || source->value.ecap != 0 || source->value.icap != 0 || source->value.len != 0 || source->value.seed != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic(\"Map inactivo conserva almacenamiento u OwnerId\");\n\
         }}\n\
         static inline lg_owned_{mangle} lg_owned_{mangle}_init({name} value, uint32_t function, uint32_t index, uint32_t kind) {{\n\
             {name}_validate(&value);\n\
             return (lg_owned_{mangle}){{ .value = value, .owner = {{ function, index, kind }}, .active = 1 }};\n\
         }}\n\
         static inline lg_owned_{mangle} lg_owned_{mangle}_move(lg_owned_{mangle} *source) {{\n\
             lg_owned_{mangle}_validate(source);\n\
             if (!source->active) lg_panic(\"transferencia de Map inactivo\");\n\
             lg_owned_{mangle} moved = *source;\n\
             *source = (lg_owned_{mangle}){{ 0 }};\n\
             return moved;\n\
         }}\n\
         static inline void lg_owned_{mangle}_drop(lg_owned_{mangle} *source) {{\n\
             lg_owned_{mangle}_validate(source);\n\
             if (source->active) {{\n\
                 lg_drop_{mangle}(&source->value);\n\
                 *source = (lg_owned_{mangle}){{ 0 }};\n\
             }}\n\
         }}\n"
    ));
    output
}

fn emit_map_helpers(resources: &ResourceSsaModule) -> String {
    fn collect(ty: &Type, seen: &mut BTreeSet<Type>, output: &mut Vec<Type>) {
        if let Some((key, value)) = map_types(ty) {
            collect(key, seen, output);
            collect(value, seen, output);
            if is_supported_map(ty) && seen.insert(ty.clone()) {
                output.push(ty.clone());
            }
        } else if let Type::Vega { args, .. } = ty {
            for argument in args {
                collect(argument, seen, output);
            }
        }
    }

    let mut maps = Vec::new();
    let mut seen = BTreeSet::new();
    for function in &resources.functions {
        for value in &function.values {
            collect(&value.ty, &mut seen, &mut maps);
        }
        for (_, local_ty, _) in &function.locals {
            collect(local_ty, &mut seen, &mut maps);
        }
        collect(&function.return_type, &mut seen, &mut maps);
    }
    let mut output = String::new();
    let mut option_types = BTreeSet::new();
    let mut list_instances = BTreeSet::new();
    // Emit every concrete List instance used by the frontend, not only
    // auxiliary lists reachable through a Map. Nested lists need their own
    // storage, move, clone and recursive drop helpers as well.
    for function in &resources.functions {
        for value in &function.values {
            if is_supported_recursive_list(&value.ty) {
                emit_list_helpers_for_type(&value.ty, &mut list_instances, &mut output);
            }
        }
        for (_, local_ty, _) in &function.locals {
            if is_supported_recursive_list(local_ty) {
                emit_list_helpers_for_type(local_ty, &mut list_instances, &mut output);
            }
        }
        if is_supported_recursive_list(&function.return_type) {
            emit_list_helpers_for_type(&function.return_type, &mut list_instances, &mut output);
        }
    }
    for ty in maps {
        let value_ty = map_value_type(&ty).expect("supported Map has a value type");
        let (key_ty, _) = map_types(&ty).expect("supported Map has two arguments");
        emit_list_helpers_for_type(key_ty, &mut list_instances, &mut output);
        emit_list_helpers_for_type(value_ty, &mut list_instances, &mut output);
        if !matches!(value_ty, Type::I64 | Type::String) && list_instances.insert(value_ty.clone())
        {
            output.push_str(&emit_owned_list_instance(value_ty));
        }
        if *value_ty != Type::I64 && option_types.insert(value_ty.clone()) {
            output.push_str(
                &emit_option_declaration(value_ty)
                    .expect("supported Map value has an Option representation"),
            );
        }
        output.push_str(&emit_map_instance(&ty));
    }
    for function in &resources.functions {
        for value in &function.values {
            if let Some(payload) = option_payload_type(&value.ty) {
                if *payload != Type::I64 && option_types.insert(payload.clone()) {
                    if let Some(declaration) = emit_option_declaration(payload) {
                        output.push_str(&declaration);
                    }
                }
            }
        }
    }
    for value_ty in option_types {
        output.push_str(
            &emit_option_helpers(&value_ty)
                .expect("supported resource value has Option ownership helpers"),
        );
    }
    output
}

fn ssa_name(value: ValueId) -> String {
    format!("ssa_{}", value.0)
}

struct FunctionEmitter<'a> {
    source: &'a ResourceSsaFunction,
    resource: &'a ResourceSsaFunction,
    functions: &'a HashMap<String, &'a ResourceSsaFunction>,
    symbols: &'a HashMap<String, String>,
    expressions: BTreeMap<ValueId, &'a crate::resource_ir::ResourceValue>,
    emitted: BTreeSet<ValueId>,
    executed_list_mutations: BTreeSet<ValueId>,
    value_slots: HashMap<ValueId, crate::verified_ir::LocalId>,
    owned_values: BTreeSet<ValueId>,
    consumed_owned_values: BTreeSet<ValueId>,
    pending_moves: HashMap<crate::verified_ir::LocalId, Vec<String>>,
    deferred_return_drops: Vec<(crate::verified_ir::LocalId, Type)>,
    deferred_expression_drops: Vec<(ValueId, crate::verified_ir::LocalId, Type)>,
    pending_pattern_reads: Vec<(String, Type)>,
    completed_moves: HashMap<crate::verified_ir::LocalId, usize>,
    remaining_move_events: HashMap<crate::verified_ir::LocalId, usize>,
    for_exits: BTreeMap<u32, Vec<u32>>,
    for_struct_bindings: HashMap<crate::verified_ir::LocalId, u32>,
    next_transfer: usize,
    output: String,
    external_calls: &'a [String],
    external_generics: &'a [crate::resource_ir::ResourceExternalGeneric],
    layouts: &'a [crate::verified_ir::FrontendTypeLayout],
}

impl<'a> FunctionEmitter<'a> {
    fn new(
        source: &'a ResourceSsaFunction,
        resource: &'a ResourceSsaFunction,
        functions: &'a HashMap<String, &'a ResourceSsaFunction>,
        symbols: &'a HashMap<String, String>,
        external_calls: &'a [String],
        external_generics: &'a [crate::resource_ir::ResourceExternalGeneric],
        layouts: &'a [crate::verified_ir::FrontendTypeLayout],
    ) -> Self {
        let mut value_slots = resource
            .owner_model
            .temporary_values
            .iter()
            .copied()
            .collect::<HashMap<_, _>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                match instruction {
                    ResourceInstruction::AllocateString {
                        value,
                        owner_slot: Some(slot),
                        ..
                    }
                    | ResourceInstruction::Allocate {
                        value,
                        owner_slot: Some(slot),
                        kind: crate::resource_ir::ContainerKind::List,
                        ..
                    } => {
                        value_slots.insert(*value, *slot);
                    }
                    _ => {}
                }
            }
        }
        let mut owned_values = resource
            .values
            .iter()
            .filter(|expression| {
                expression.ty.is_resource()
                    && expression.access == crate::resource_ir::ResourceAccess::Own
            })
            .map(|expression| expression.id)
            .collect::<BTreeSet<_>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                match instruction {
                    ResourceInstruction::AssignOwner { value, .. } => {
                        if resource.values.iter().any(|expression| {
                            expression.id == *value && expression.ty.is_resource()
                        }) {
                            owned_values.insert(*value);
                        }
                    }
                    ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                        if let Some(crate::resource_ir::ResourceValue {
                            kind:
                                crate::resource_ir::ResourceValueOperation::Call {
                                    arguments,
                                    argument_modes,
                                    ..
                                },
                            ..
                        }) = resource
                            .values
                            .iter()
                            .find(|expression| expression.id == *call)
                        {
                            for (argument, mode) in arguments.iter().zip(argument_modes) {
                                if *mode == ParamMode::Own
                                    && resource.values.iter().any(|expression| {
                                        expression.id == *argument && expression.ty.is_resource()
                                    })
                                {
                                    owned_values.insert(*argument);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let crate::ownership_cfg::OwnershipTerminator::Return(Some(value)) =
                &block.terminator
            {
                if resource.owner_model.return_type.is_resource() {
                    owned_values.insert(*value);
                }
            }
        }
        let mut remaining_move_events = HashMap::new();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::MoveOwner { place } = instruction {
                    *remaining_move_events.entry(place.local).or_insert(0) += 1;
                }
            }
        }
        let mut for_exits = BTreeMap::<u32, Vec<u32>>::new();
        for block in &resource.blocks {
            if let crate::ownership_cfg::OwnershipTerminator::ForNext { exit, .. } =
                &block.terminator
            {
                for_exits.entry(*exit).or_default().push(block.id);
            }
        }
        let for_struct_bindings = resource
            .blocks
            .iter()
            .filter_map(|block| {
                let crate::ownership_cfg::OwnershipTerminator::ForNext {
                    iterable,
                    pattern: crate::verified_ir::FrontendPattern::Bind(local),
                    ..
                } = &block.terminator
                else {
                    return None;
                };
                let element = resource
                    .values
                    .get(iterable.0 as usize)
                    .filter(|expression| expression.id == *iterable)
                    .and_then(|expression| list_element_type(&expression.ty))?;
                is_nominal_owned_type(element).then_some((*local, block.id))
            })
            .collect();
        Self {
            source,
            resource,
            functions,
            symbols,
            expressions: resource
                .values
                .iter()
                .map(|value| (value.id, value))
                .collect(),
            emitted: BTreeSet::new(),
            executed_list_mutations: BTreeSet::new(),
            value_slots,
            owned_values,
            consumed_owned_values: BTreeSet::new(),
            pending_moves: HashMap::new(),
            deferred_return_drops: Vec::new(),
            deferred_expression_drops: Vec::new(),
            pending_pattern_reads: Vec::new(),
            completed_moves: HashMap::new(),
            remaining_move_events,
            for_exits,
            for_struct_bindings,
            next_transfer: 0,
            output: String::new(),
            external_calls,
            external_generics,
            layouts,
        }
    }

    fn local_access(&self, local: crate::verified_ir::LocalId) -> String {
        self.for_struct_bindings
            .get(&local)
            .map(|block| format!("(*for_item_{block})"))
            .unwrap_or_else(|| {
                if self.local_type(local).is_ok_and(|(ty, mode)| {
                    (is_nominal_owned_type(ty)
                        && matches!(mode, Some(ParamMode::Read | ParamMode::Mut)))
                        || (matches!(ty, Type::Bool | Type::I64) && mode == Some(ParamMode::Mut))
                }) {
                    format!("(*{})", local_name(local))
                } else {
                    local_name(local)
                }
            })
    }

    fn nominal_read_argument(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if !is_nominal_owned_type(&expression.ty) {
            return Err(err(
                &self.source.name,
                "vista nominal requiere un tipo nominal propietario",
            ));
        }
        match &expression.kind {
            crate::resource_ir::ResourceValueOperation::Local(local) => {
                let (_, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) {
                    Ok(local_name(*local))
                } else {
                    Ok(format!("&{}", local_name(*local)))
                }
            }
            crate::resource_ir::ResourceValueOperation::Field { .. } => {
                let (local, fields) = self.local_field_path(id).ok_or_else(|| {
                    err(&self.source.name, "vista de campo nominal sin origen local")
                })?;
                let access = self.local_access(local);
                let path = fields
                    .iter()
                    .map(|field| format!(".f_{}", ident(field)))
                    .collect::<String>();
                Ok(format!("&{}{}", access, path))
            }
            _ => {
                self.emit_expression(id)?;
                Ok(self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(|slot| format!("&{}", local_name(slot)))
                    .unwrap_or_else(|| format!("&{}", ssa_name(id))))
            }
        }
    }

    fn local_field_path(&self, id: ValueId) -> Option<(crate::verified_ir::LocalId, Vec<String>)> {
        let expression = self.resource.values.get(id.0 as usize)?;
        if expression.id != id {
            return None;
        }
        match &expression.kind {
            crate::resource_ir::ResourceValueOperation::Local(local) => Some((*local, Vec::new())),
            crate::resource_ir::ResourceValueOperation::Field { base, name } => {
                let (local, mut fields) = self.local_field_path(*base)?;
                fields.push(name.clone());
                Some((local, fields))
            }
            _ => None,
        }
    }

    fn expression(&self, id: ValueId) -> Result<&'a crate::resource_ir::ResourceValue> {
        self.expressions
            .get(&id)
            .copied()
            .ok_or_else(|| err(&self.source.name, format!("ValueId {} inexistente", id.0)))
    }

    fn local_type(
        &self,
        local: crate::verified_ir::LocalId,
    ) -> Result<(&'a Type, Option<ParamMode>)> {
        self.resource
            .locals
            .get(local.0 as usize)
            .filter(|entry| entry.0 == local)
            .map(|entry| (&entry.1, entry.2))
            .ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("LocalId {} inexistente", local.0),
                )
            })
    }

    fn owner_for(&self, value: ValueId, ty: &Type) -> Result<crate::owner_model::OwnerId> {
        self.resource
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value && &binding.ty == ty)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("ValueId {} no conserva OwnerId para {:?}", value.0, ty),
                )
            })
    }

    fn list_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_supported_list(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es una List admitida", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    fn list_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            let (_, mode) = self.local_type(*local)?;
            if mode == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
        }
        let owned = owned_list_type(&expression.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin representación propietaria: {:?}", expression.ty),
            )
        })?;
        Ok(format!("{}_borrow(&{})", owned, self.list_source(value)?))
    }

    fn list_mut_expression(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Err(err(
                    &self.source.name,
                    "no se puede mutar un parámetro List[Int] read",
                ));
            }
        }
        let owned = owned_list_type(&expression.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin representación propietaria: {:?}", expression.ty),
            )
        })?;
        Ok(format!("{}_mut(&{})", owned, self.list_source(value)?))
    }

    fn list_string_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_list_string(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es List[String]", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    fn list_string_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
        }
        Ok(format!(
            "lg_owned_list_owned_str_borrow(&{})",
            self.list_string_source(value)?
        ))
    }

    fn generic_list_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        let ty = &expression.ty;
        if !is_supported_list(ty) || is_list_i64(ty) || is_list_string(ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es una List auxiliar admitida", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        if let Some(local) = local {
            if self.local_type(local)?.1 == Some(ParamMode::Read) {
                return Ok(local_name(local));
            }
        }
        let source = local.map(local_name).unwrap_or_else(|| ssa_name(value));
        let owned = owned_list_type(ty).expect("supported auxiliary List has an owned type");
        Ok(format!("{owned}_borrow(&{source})"))
    }

    fn map_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_supported_map(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es un Map admitido", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    fn map_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        let source = self.map_source(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Ok(source);
            }
        }
        Ok(format!("{}.value", source))
    }

    fn map_mut_expression(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Err(err(
                    &self.source.name,
                    "no se puede mutar un parámetro Map read",
                ));
            }
        }
        Ok(format!("&{}.value", self.map_source(value)?))
    }

    fn emit_list_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction::Allocate {
            value,
            owner_slot,
            kind: crate::resource_ir::ContainerKind::List,
            capacity,
            ..
        } = instruction
        else {
            return Ok(false);
        };
        let ty = &self.expression(*value)?.ty;
        if !is_supported_list(ty) {
            return Err(err(
                &self.source.name,
                format!("Allocate List para ValueId {} con tipo {:?}", value.0, ty),
            ));
        }
        let owner = self.owner_for(*value, ty)?;
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        let storage = list_storage_type(ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin almacenamiento C: {:?}", ty),
            )
        })?;
        let owned = owned_list_type(ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin propietario C: {:?}", ty),
            )
        })?;
        self.output.push_str(&format!(
            "    {} = {}_init({}_new(INT64_C({})), {}u, {}u, {}u);\n",
            destination,
            owned,
            storage,
            capacity,
            owner.function,
            owner.index,
            owner_kind(owner.kind)
        ));
        Ok(true)
    }

    fn emit_map_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction::Allocate {
            value,
            owner_slot,
            kind: crate::resource_ir::ContainerKind::Map,
            capacity,
            ..
        } = instruction
        else {
            return Ok(false);
        };
        let ty = &self.expression(*value)?.ty;
        if !is_supported_map(ty) {
            return Err(err(
                &self.source.name,
                format!(
                    "Allocate Map para ValueId {} con tipo no admitido {:?}",
                    value.0, ty
                ),
            ));
        }
        let owner = self.owner_for(*value, ty)?;
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_{}_init(lg_{}_new_with_capacity(INT64_C({})), {}u, {}u, {}u);\n",
            destination,
            map_mangle(ty).expect("supported Map has a generated name"),
            map_mangle(ty).expect("supported Map has a generated name"),
            capacity,
            owner.function,
            owner.index,
            owner_kind(owner.kind)
        ));
        Ok(true)
    }

    fn emit_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction::AllocateString {
            value,
            owner_slot,
            owner,
            bytes,
            byte_len,
            capacity,
            ..
        } = instruction
        else {
            return Ok(false);
        };
        if usize::try_from(*byte_len).ok() != Some(bytes.len())
            || *capacity < *byte_len
            || std::str::from_utf8(bytes).is_err()
        {
            return Err(err(
                &self.source.name,
                format!("AllocateString inválido para OwnerId {:?}", owner),
            ));
        }
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        let kind = owner_kind(owner.kind);
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_str_init(lg_lit({}, {}), {}u, {}u, {}u);\n",
            destination,
            c_bytes(bytes),
            byte_len,
            owner.function,
            owner.index,
            kind
        ));
        Ok(true)
    }

    fn emit_list_mutation(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListOperation,
        arguments: &[ValueId],
        inserted_id: Option<crate::resource_ir::DynamicElementId>,
    ) -> Result<()> {
        let expression = self.expression(call)?.clone();
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "ListMutate ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let list_ty = self.expression(container)?.ty.clone();
        let element_ty = list_element_type(&list_ty).cloned().ok_or_else(|| {
            err(
                &self.source.name,
                format!("ListMutate sobre tipo no List: {:?}", list_ty),
            )
        })?;
        if !is_supported_list(&list_ty) || *receiver != container || call_arguments != arguments {
            return Err(err(
                &self.source.name,
                format!(
                    "ListMutate ValueId {} no coincide con su receptor, tipo o argumentos",
                    call.0
                ),
            ));
        }
        let storage = list_storage_type(&list_ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin almacenamiento C: {:?}", list_ty),
            )
        })?;
        let target = self.list_mut_expression(container)?;
        match operation {
            crate::resource_ir::ListOperation::Push
                if matches!(name.as_str(), "push" | "append")
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == element_ty
                    && inserted_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::ListValue
                    }) =>
            {
                let argument = arguments[0];
                if element_ty == Type::I64 {
                    self.emit_expression(argument)?;
                    self.output.push_str(&format!(
                        "    {}_push({}, ssa_{});\n",
                        storage, target, argument.0
                    ));
                } else {
                    let value = self.owned_expression(argument)?;
                    self.output
                        .push_str(&format!("    {}_push({}, {});\n", storage, target, value));
                }
            }
            crate::resource_ir::ListOperation::Pop
                if name == "pop"
                    && arguments.is_empty()
                    && option_payload_type(&expression.ty) == Some(&element_ty)
                    && inserted_id.is_none()
                    && element_ty == Type::I64 =>
            {
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_pop({});\n",
                    ssa_name(call),
                    target
                ));
            }
            crate::resource_ir::ListOperation::Pop
                if name == "pop"
                    && arguments.is_empty()
                    && element_ty == Type::String
                    && option_payload_type(&expression.ty) == Some(&Type::String)
                    && inserted_id.is_none() =>
            {
                let option = option_type_name(&Type::String).expect("Option[String] has a C type");
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = ({}){{ .owner = {{ {}u, {}u, {}u }}, .active = 1 }};\n",
                    destination,
                    option,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
                self.output.push_str(&format!(
                    "    {}.is_some = lg_list_owned_str_pop({}, &{}.value);\n",
                    destination, target, destination
                ));
            }
            crate::resource_ir::ListOperation::Clear
                if name == "clear" && arguments.is_empty() && inserted_id.is_none() =>
            {
                self.output
                    .push_str(&format!("    {}_clear({});\n", storage, target));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación List {:?} no soportada o incoherente para '{}' con elemento {:?}",
                        operation, name, element_ty
                    ),
                ));
            }
        }
        self.executed_list_mutations.insert(call);
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_list_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_list_i64(&self.expression(receiver)?.ty) {
            return Err(err(
                &self.source.name,
                format!("método `{}` requiere List[Int]", name),
            ));
        }
        let view = self.list_view_expression(receiver)?;
        match name {
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            "contains"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && *return_type == Type::Bool =>
            {
                self.emit_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_contains({}, ssa_{});\n",
                    ssa_name(call),
                    view,
                    arguments[0].0
                ));
            }
            "get"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && is_option_i64(return_type) =>
            {
                self.emit_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_get({}, ssa_{});\n",
                    ssa_name(call),
                    view,
                    arguments[0].0
                ));
            }
            "clone" => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "List.clone ValueId {} no tiene ListClone previo en Resource SSA",
                        call.0
                    ),
                ));
            }
            "push" | "append" | "pop" | "clear" => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "List.{} ValueId {} no tiene ListMutate previo en Resource SSA",
                        name, call.0
                    ),
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "llamada List[Int].{} no soportada con firma {:?} -> {:?}",
                        name, arguments, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    fn emit_list_string_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_list_string(&self.expression(receiver)?.ty) {
            return Err(err(
                &self.source.name,
                format!("método `{}` requiere List[String]", name),
            ));
        }
        let view = self.list_string_view_expression(receiver)?;
        match name {
            "get"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && option_payload_type(return_type) == Some(&Type::String) =>
            {
                self.emit_expression(arguments[0])?;
                let option = option_type_name(&Type::String).expect("Option[String] type");
                let owner = self.owner_for(call, return_type)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = ({}){{ .owner = {{ {}u, {}u, {}u }}, .active = 1 }};\n    if (ssa_{} < 0 || ssa_{} >= {}.len) lg_panic(\"List[String].get fuera de rango\");\n    {}.is_some = true;\n    {}.value = lg_owned_str_clone_dynamic(&{}.ptr[ssa_{}]);\n",
                    destination, option, owner.function, owner.index, owner_kind(owner.kind), arguments[0].0, arguments[0].0, view, destination, destination, view, arguments[0].0
                ));
            }
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            "contains"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::String
                    && *return_type == Type::Bool =>
            {
                let key = self.view_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_owned_str_contains({}, {});\n",
                    ssa_name(call),
                    view,
                    key
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "llamada List[String].{} no soportada con firma {:?} -> {:?}",
                        name, arguments, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    fn emit_generic_list_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        let ty = &self.expression(receiver)?.ty;
        if !is_supported_list(ty) || is_list_i64(ty) || is_list_string(ty) {
            return Err(err(
                &self.source.name,
                format!(
                    "método `{}` requiere una List auxiliar, recibió {:?}",
                    name, ty
                ),
            ));
        }
        let view = self.generic_list_view_expression(receiver)?;
        match name {
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!("List auxiliar.{} no soportado para {:?}", name, ty),
                ));
            }
        }
        Ok(())
    }

    fn emit_map_insert(
        &mut self,
        container: ValueId,
        key: ValueId,
        value: ValueId,
        key_id: crate::resource_ir::DynamicElementId,
        value_id: crate::resource_ir::DynamicElementId,
    ) -> Result<()> {
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        let value_type = map_value_type(&map_type).cloned();
        if !is_supported_map(&map_type)
            || key_type.as_ref() != Some(&self.expression(key)?.ty)
            || value_type.as_ref() != Some(&self.expression(value)?.ty)
            || key_id.container != container
            || value_id.container != container
            || key_id.role != crate::resource_ir::ElementRole::MapKey
            || value_id.role != crate::resource_ir::ElementRole::MapValue
            || key_id == value_id
        {
            return Err(err(
                &self.source.name,
                "MapInsert no conserva tipos o identidades independientes de clave y valor",
            ));
        }
        let key_value = if key_type == Some(Type::String) {
            self.owned_expression(key)?
        } else {
            self.emit_expression(key)?;
            ssa_name(key)
        };
        let value = if self.expression(value)?.ty.is_resource() {
            self.owned_expression(value)?
        } else {
            self.emit_expression(value)?;
            ssa_name(value)
        };
        let target = self.map_mut_expression(container)?;
        let name = map_mangle(&map_type).expect("supported Map has a generated name");
        self.output.push_str(&format!(
            "    lg_{}_set({}, {}, {});\n",
            name, target, key_value, value
        ));
        Ok(())
    }

    fn emit_map_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapReadOperation,
        arguments: &[ValueId],
    ) -> Result<()> {
        let expression = self.expression(call)?;
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "MapRead ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        if *receiver != container || call_arguments != arguments || !is_supported_map(&map_type) {
            return Err(err(
                &self.source.name,
                format!(
                    "MapRead ValueId {} no coincide con su receptor o argumentos",
                    call.0
                ),
            ));
        }
        let map = self.map_view_expression(container)?;
        let map_name = map_mangle(&map_type).expect("supported Map has a generated name");
        match operation {
            crate::resource_ir::MapReadOperation::Get
                if name == "get"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && option_payload_type(&expression.ty) == map_value_type(&map_type)
                    && map_value_type(&map_type).is_some_and(supports_map_option_value) =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = lg_{}_get({}, {});\n",
                    destination, map_name, map, key
                ));
                if expression.ty.is_resource() {
                    let owner = self.owner_for(call, &expression.ty)?;
                    self.output.push_str(&format!(
                        "    {}.owner = (lg_owner_id){{ {}u, {}u, {}u }};\n",
                        destination,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                }
            }
            crate::resource_ir::MapReadOperation::ContainsKey
                if name == "contains_key"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && expression.ty == Type::Bool =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                self.output.push_str(&format!(
                    "    {} = lg_{}_contains_key({}, {});\n",
                    ssa_name(call),
                    map_name,
                    map,
                    key
                ));
            }
            crate::resource_ir::MapReadOperation::Keys
                if name == "keys"
                    && arguments.is_empty()
                    && ((key_type == Some(Type::String) && is_list_string(&expression.ty))
                        || (key_type == Some(Type::I64) && is_list_i64(&expression.ty))) =>
            {
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                if key_type == Some(Type::String) {
                    self.output.push_str(&format!(
                        "    {} = lg_owned_list_owned_str_init(lg_{}_keys({}), {}u, {}u, {}u);\n",
                        destination,
                        map_name,
                        map,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                } else {
                    self.output.push_str(&format!(
                        "    {} = lg_owned_list_i64_init(lg_{}_keys({}), {}u, {}u, {}u);\n",
                        destination,
                        map_name,
                        map,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                }
            }
            crate::resource_ir::MapReadOperation::Values
                if name == "values"
                    && arguments.is_empty()
                    && list_element_type(&expression.ty) == map_value_type(&map_type)
                    && is_supported_list(&expression.ty) =>
            {
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                let owned = owned_list_type(&expression.ty)
                    .expect("supported Map values have an owned List type");
                self.output.push_str(&format!(
                    "    {} = {}_init(lg_{}_values({}), {}u, {}u, {}u);\n",
                    destination,
                    owned,
                    map_name,
                    map,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
            }
            crate::resource_ir::MapReadOperation::Len
                if name == "len" && arguments.is_empty() && expression.ty == Type::I64 =>
            {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), map));
            }
            crate::resource_ir::MapReadOperation::IsEmpty
                if name == "is_empty" && arguments.is_empty() && expression.ty == Type::Bool =>
            {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), map));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación Map[Int, Int] {:?} no soportada o incoherente para `{}`",
                        operation, name
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_map_mutation(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapOperation,
        arguments: &[ValueId],
        inserted_key_id: Option<crate::resource_ir::DynamicElementId>,
        inserted_value_id: Option<crate::resource_ir::DynamicElementId>,
    ) -> Result<()> {
        let expression = self.expression(call)?;
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            argument_modes,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "MapMutate ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        let value_type = map_value_type(&map_type).cloned();
        if *receiver != container || call_arguments != arguments || !is_supported_map(&map_type) {
            return Err(err(
                &self.source.name,
                format!(
                    "MapMutate ValueId {} no coincide con su receptor o argumentos",
                    call.0
                ),
            ));
        }
        let target = self.map_mut_expression(container)?;
        let map_name = map_mangle(&map_type).expect("supported Map has a generated name");
        match operation {
            crate::resource_ir::MapOperation::Insert
                if name == "insert"
                    && arguments.len() == 2
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && value_type.as_ref() == Some(&self.expression(arguments[1])?.ty)
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own, ParamMode::Own]
                    && inserted_key_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapKey
                    })
                    && inserted_value_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapValue
                    })
                    && inserted_key_id != inserted_value_id =>
            {
                let key = if key_type == Some(Type::String) {
                    self.owned_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                let value = if self.expression(arguments[1])?.ty.is_resource() {
                    self.owned_expression(arguments[1])?
                } else {
                    self.emit_expression(arguments[1])?;
                    ssa_name(arguments[1])
                };
                self.output.push_str(&format!(
                    "    lg_{}_set({}, {}, {});\n",
                    map_name, target, key, value
                ));
            }
            crate::resource_ir::MapOperation::Remove
                if name == "remove"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && option_payload_type(&expression.ty) == map_value_type(&map_type)
                    && map_value_type(&map_type).is_some_and(supports_map_option_value)
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = lg_{}_remove({}, {});\n",
                    destination, map_name, target, key
                ));
                if expression.ty.is_resource() {
                    let owner = self.owner_for(call, &expression.ty)?;
                    self.output.push_str(&format!(
                        "    {}.owner = (lg_owner_id){{ {}u, {}u, {}u }};\n",
                        destination,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                }
            }
            crate::resource_ir::MapOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                self.output
                    .push_str(&format!("    lg_{}_clear({});\n", map_name, target));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación Map admitido {:?} no soportada o incoherente para `{}`",
                        operation, name
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_option_i64_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_option_i64(&self.expression(receiver)?.ty) || !arguments.is_empty() {
            return Err(err(
                &self.source.name,
                format!(
                    "Option[Int].{} requiere un receptor válido y cero argumentos",
                    name
                ),
            ));
        }
        self.emit_expression(receiver)?;
        match name {
            "is_some" if *return_type == Type::Bool => self.output.push_str(&format!(
                "    {} = ssa_{}.is_some;\n",
                ssa_name(call),
                receiver.0
            )),
            "is_none" if *return_type == Type::Bool => self.output.push_str(&format!(
                "    {} = !ssa_{}.is_some;\n",
                ssa_name(call), receiver.0
            )),
            "unwrap" if *return_type == Type::I64 => self.output.push_str(&format!(
                "    if (!ssa_{}.is_some) lg_panic(\"unwrap sobre None\");\n    {} = ssa_{}.value;\n",
                receiver.0,
                ssa_name(call),
                receiver.0
            )),
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "método Option[Int].{} no soportado o con retorno {:?}",
                        name, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    fn emit_result_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        let result = self.expression(receiver)?.clone();
        let (ok_type, _) = result_types(&result.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("ValueId {} no es Result", receiver.0),
            )
        })?;
        if !arguments.is_empty() {
            return Err(err(
                &self.source.name,
                format!("Result.{name} no admite argumentos"),
            ));
        }
        match name {
            "is_ok" | "is_err" if *return_type == Type::Bool => {
                self.emit_expression(receiver)?;
                let source =
                    if let crate::resource_ir::ResourceValueOperation::Local(local) = result.kind {
                        if result.access == crate::resource_ir::ResourceAccess::Own {
                            ssa_name(receiver)
                        } else {
                            local_name(local)
                        }
                    } else {
                        self.value_slots
                            .get(&receiver)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(receiver))
                    };
                let predicate = if name == "is_ok" {
                    format!("{}.ok", source)
                } else {
                    format!("(!{}.ok)", source)
                };
                self.output
                    .push_str(&format!("    {} = {};\n", ssa_name(call), predicate));
            }
            "unwrap" if return_type == ok_type => {
                let result_c_type = c_owned_type(&result.ty, None)
                    .ok_or_else(|| err(&self.source.name, "Result sin tipo C"))?;
                let result_drop = c_owned_drop(&result.ty)
                    .ok_or_else(|| err(&self.source.name, "Result sin Drop C"))?;
                let payload_move = c_move_symbol(ok_type);
                let moved = self.owned_expression(receiver)?;
                let temporary = format!("result_unwrap_{}", call.0);
                self.output.push_str(&format!(
                    "    {} {} = {};\n    if (!{}.ok) lg_panic(\"unwrap sobre Err\");\n",
                    result_c_type, temporary, moved, temporary
                ));
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                if ok_type.is_resource() {
                    let move_symbol = payload_move.ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("payload Result sin move C: {:?}", ok_type),
                        )
                    })?;
                    self.output.push_str(&format!(
                        "    {} = {}(&{}.as.ok_v);\n",
                        destination, move_symbol, temporary
                    ));
                } else if *ok_type != Type::Unit {
                    self.output
                        .push_str(&format!("    {} = {}.as.ok_v;\n", destination, temporary));
                }
                self.output
                    .push_str(&format!("    {}(&{});\n", result_drop, temporary));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "método Result.{name} no soportado o con retorno {:?}",
                        return_type
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_net_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
    ) -> Result<()> {
        let receiver_type = self.expression(receiver)?.ty.clone();
        let return_type = self.expression(call)?.ty.clone();
        let receiver_name = match self.expression(receiver)?.kind {
            crate::resource_ir::ResourceValueOperation::Local(local) => self.local_access(local),
            _ => {
                return Err(err(
                    &self.source.name,
                    "receptor net requiere handle local verificado",
                ))
            }
        };
        let destination = self
            .value_slots
            .get(&call)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(call));
        let result_name = type_mangle(&return_type)
            .ok_or_else(|| err(&self.source.name, "retorno net sin representación Result C"))?;
        let error_name = format!("net_error_{}", call.0);
        match (receiver_type, name, arguments.len()) {
            (Type::Vega { ref head, .. }, "accept", 0) if head == "Listener" => {
                let valid = matches!(result_types(&return_type), Some((ok, error))
                    if matches!(ok, Type::Vega { head, .. } if head == "Conn") && is_error_type(error));
                if !valid {
                    return Err(err(
                        &self.source.name,
                        "Listener.accept no coincide con el contrato verificado",
                    ));
                }
                self.output.push_str(&format!(
                    "    lg_Conn net_conn_{} = {{ .fd = -1 }}; lg_Error {} = {{0}};\n    if (lg_net_accept({}, &net_conn_{}, &{})) {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = net_conn_{} }} }}; else {} = (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                    call.0, error_name, receiver_name, call.0, error_name,
                    destination, result_name, call.0,
                    destination, result_name, error_name
                ));
            }
            (Type::Vega { ref head, .. }, "read_request", 0) if head == "Conn" => {
                let valid = matches!(result_types(&return_type), Some((ok, error))
                    if matches!(ok, Type::Vega { head, .. } if head == "Request") && is_error_type(error));
                if !valid {
                    return Err(err(
                        &self.source.name,
                        "Conn.read_request no coincide con el contrato verificado",
                    ));
                }
                self.output.push_str(&format!(
                    "    lg_str net_method_{4} = {{0}}, net_path_{4} = {{0}}, net_headers_{4} = {{0}}, net_body_{4} = {{0}}; lg_Error {1} = {{0}};\n    if (lg_net_read_request({0}, &net_method_{4}, &net_path_{4}, &net_headers_{4}, &net_body_{4}, &{1})) {2} = (lg_{3}){{ .ok = true, .as = {{ .ok_v = (lg_Request){{ .f_method = lg_owned_str_from_runtime(net_method_{4}), .f_path = lg_owned_str_from_runtime(net_path_{4}), .f_headers = lg_owned_str_from_runtime(net_headers_{4}), .f_body = lg_owned_str_from_runtime(net_body_{4}) }} }} }}; else {2} = (lg_{3}){{ .ok = false, .as = {{ .err_v = {1} }} }};\n",
                    receiver_name, error_name, destination, result_name, call.0
                ));
            }
            (Type::Vega { ref head, .. }, "respond", 2) if head == "Conn" => {
                if arguments.len() != 2
                    || self.expression(arguments[0])?.ty != Type::I64
                    || self.expression(arguments[1])?.ty != Type::String
                    || !matches!(result_types(&return_type), Some((Type::Unit, error)) if is_error_type(error))
                {
                    return Err(err(
                        &self.source.name,
                        "Conn.respond no coincide con el contrato verificado",
                    ));
                }
                self.emit_expression(arguments[0])?;
                let body = self.view_expression(arguments[1])?;
                self.output.push_str(&format!(
                    "    lg_Error {} = {{0}}; if (lg_net_respond({}, ssa_{}, {}, &{})) {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = 0 }} }}; else {} = (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                    error_name, receiver_name, arguments[0].0, body, error_name,
                    destination, result_name, destination, result_name, error_name
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!("operación net no soportada: {}", name),
                ))
            }
        }
        Ok(())
    }

    fn emit_owned_option_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        let option = self.expression(receiver)?.clone();
        let payload = option_payload_type(&option.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("ValueId {} no es Option", receiver.0),
            )
        })?;
        if *payload == Type::I64 || !is_supported_option(&option.ty) || !arguments.is_empty() {
            return Err(err(
                &self.source.name,
                format!("Option<{payload:?}>.{name} no soportado"),
            ));
        }
        self.emit_expression(receiver)?;
        let source = if let crate::resource_ir::ResourceValueOperation::Local(local) = option.kind {
            if option.access == crate::resource_ir::ResourceAccess::Own {
                ssa_name(receiver)
            } else {
                local_name(local)
            }
        } else {
            self.value_slots
                .get(&receiver)
                .copied()
                .map(local_name)
                .unwrap_or_else(|| ssa_name(receiver))
        };
        match name {
            "is_some" if *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = {}.is_some;\n", ssa_name(call), source))
            }
            "is_none" if *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = !{}.is_some;\n", ssa_name(call), source))
            }
            "unwrap" if *payload == Type::Bool && return_type == payload => {
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    if (!{}.is_some) lg_panic(\"unwrap sobre None\");\n    {} = {}.value;\n",
                    source, destination, source
                ));
            }
            "unwrap" if return_type == payload => {
                let option_type = option_type_name(payload).ok_or_else(|| {
                    err(
                        &self.source.name,
                        format!("Option<{payload:?}> sin representación C"),
                    )
                })?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = {}_unwrap(&{});\n",
                    destination, option_type, source
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "método Option<{payload:?}>.{name} no soportado o con retorno {:?}",
                        return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    fn view_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if expression.ty != Type::String {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es String", id.0),
            ));
        }
        if let crate::resource_ir::ResourceValueOperation::Index { base, index } = expression.kind {
            let base_type = self.expression(base)?.ty.clone();
            if map_value_type(&base_type) == Some(&Type::String) {
                let (key_type, _) = map_types(&base_type)
                    .ok_or_else(|| err(&self.source.name, "índice Map sin firma concreta"))?;
                let map = self.map_view_expression(base)?;
                let key = if *key_type == Type::String {
                    self.view_expression(index)?
                } else {
                    self.emit_expression(index)?;
                    ssa_name(index)
                };
                let map_name = map_mangle(&base_type)
                    .ok_or_else(|| err(&self.source.name, "Map sin especialización C"))?;
                return Ok(format!(
                    "lg_owned_str_borrow(lg_{}_at({}, {}))",
                    map_name, map, key
                ));
            }
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            let (_, mode) = self.local_type(*local)?;
            if mode == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*local)));
        }
        if matches!(
            &expression.kind,
            crate::resource_ir::ResourceValueOperation::Field { .. }
        ) {
            let (local, fields) = self.local_field_path(id).ok_or_else(|| {
                err(
                    &self.source.name,
                    "vista de campo requiere una proyección local",
                )
            })?;
            let source = format!(
                "{}.{}",
                self.local_access(local),
                fields
                    .iter()
                    .map(|field| format!("f_{}", ident(field)))
                    .collect::<Vec<_>>()
                    .join(".")
            );
            let root_type = self.local_type(local)?.0;
            if is_external_record_type(root_type) {
                return Ok(source);
            }
            return Ok(format!("lg_owned_str_borrow(&{})", source));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id) {
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*slot)));
        }
        Ok(format!("lg_owned_str_borrow(&{})", ssa_name(id)))
    }

    fn owned_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if matches!(
            &expression.kind,
            crate::resource_ir::ResourceValueOperation::Field { .. }
        ) {
            let (local, fields) = self.local_field_path(id).ok_or_else(|| {
                err(
                    &self.source.name,
                    "movimiento de campo requiere una proyección local directa",
                )
            })?;
            let source = format!(
                "{}.{}",
                self.local_access(local),
                fields
                    .iter()
                    .map(|field| format!("f_{}", ident(field)))
                    .collect::<Vec<_>>()
                    .join(".")
            );
            let pending = self.pending_moves.get_mut(&local).and_then(|moves| {
                moves
                    .iter()
                    .position(|registered| registered == &source)
                    .map(|index| moves.remove(index))
            });
            if pending.is_none() {
                return Err(err(
                    &self.source.name,
                    format!(
                        "Resource SSA no registró el movimiento del campo {}",
                        source
                    ),
                ));
            }
            if !self.consumed_owned_values.insert(id) {
                return Err(err(
                    &self.source.name,
                    format!(
                        "campo propietario ValueId {} consumido más de una vez",
                        id.0
                    ),
                ));
            }
            let move_symbol = c_move_symbol(&expression.ty).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("campo propietario sin move C: {:?}", expression.ty),
                )
            })?;
            self.output.push_str(&format!(
                "    {} = {}(&{});\n",
                ssa_name(id),
                move_symbol,
                source
            ));
            return Ok(format!("{}(&{})", move_symbol, ssa_name(id)));
        }
        if expression.ty != Type::String {
            let move_symbol = c_move_symbol(&expression.ty).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!(
                        "ValueId {} no tiene move C para su tipo propietario {:?}",
                        id.0, expression.ty
                    ),
                )
            })?;
            if !self.consumed_owned_values.insert(id) {
                return Err(err(
                    &self.source.name,
                    format!("ValueId propietario {} se consume más de una vez", id.0),
                ));
            }
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if !self.emitted.insert(id) {
                    if c_has_active_state(&expression.ty) {
                        self.output.push_str(&format!(
                            "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} ya consumido\");\n",
                            ssa_name(id),
                            self.source.name,
                            id.0
                        ));
                    }
                    return Ok(format!("{move_symbol}(&{})", ssa_name(id)));
                }
                let source = if let Some(pending) = self
                    .pending_moves
                    .get_mut(&local)
                    .and_then(|moves| moves.pop())
                {
                    pending
                } else {
                    if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                        *self.completed_moves.entry(local).or_default() += 1;
                    }
                    local_name(local)
                };
                if c_has_active_state(&expression.ty) {
                    self.output.push_str(&format!(
                        "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                        source, self.source.name, source
                    ));
                }
                self.output.push_str(&format!(
                    "    {} = {}(&{});\n",
                    ssa_name(id),
                    move_symbol,
                    source
                ));
                return Ok(format!("{move_symbol}(&{})", ssa_name(id)));
            }
            self.emit_expression(id)?;
            let source = if let Some(slot) = self.value_slots.get(&id).copied() {
                if let Some(pending) = self
                    .pending_moves
                    .get_mut(&slot)
                    .and_then(|moves| moves.pop())
                {
                    pending
                } else {
                    if self.remaining_move_events.get(&slot).copied().unwrap_or(0) > 0 {
                        *self.completed_moves.entry(slot).or_default() += 1;
                    }
                    local_name(slot)
                }
            } else {
                ssa_name(id)
            };
            return Ok(format!("{}(&{})", move_symbol, source));
        }
        if !self.consumed_owned_values.insert(id) {
            return Err(err(
                &self.source.name,
                format!("ValueId String {} se consume más de una vez", id.0),
            ));
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
            if !self.emitted.insert(id) {
                self.output.push_str(&format!(
                    "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} ya consumido\");\n",
                    ssa_name(id),
                    self.source.name,
                    id.0
                ));
                return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
            }
            let source = if let Some(pending) = self
                .pending_moves
                .get_mut(&local)
                .and_then(|moves| moves.pop())
            {
                pending
            } else {
                if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(local).or_default() += 1;
                }
                local_name(local)
            };
            self.output.push_str(&format!(
                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                source, self.source.name, source
            ));
            self.output.push_str(&format!(
                "    {} = lg_owned_str_move(&{});\n",
                ssa_name(id),
                source
            ));
            return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id).copied() {
            let source = if let Some(pending) = self
                .pending_moves
                .get_mut(&slot)
                .and_then(|moves| moves.pop())
            {
                pending
            } else {
                if self.remaining_move_events.get(&slot).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(slot).or_default() += 1;
                }
                local_name(slot)
            };
            if c_has_active_state(&expression.ty) {
                self.output.push_str(&format!(
                    "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner: slot {} inactivo\");\n",
                    source, source
                ));
            }
            return Ok(format!("lg_owned_str_move(&{})", source));
        }
        self.output.push_str(&format!(
            "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} inactivo\");\n",
            ssa_name(id),
            self.source.name,
            id.0
        ));
        Ok(format!("lg_owned_str_move(&{})", ssa_name(id)))
    }

    fn emit_expression(&mut self, id: ValueId) -> Result<()> {
        if self.emitted.contains(&id) || self.executed_list_mutations.contains(&id) {
            self.emit_deferred_expression_drops(id)?;
            return Ok(());
        }
        let expression = self.expression(id)?.clone();
        match expression.kind {
            crate::resource_ir::ResourceValueOperation::String(_) => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "literal String ValueId {} no tiene AllocateString previo en Resource SSA",
                        id.0
                    ),
                ));
            }
            crate::resource_ir::ResourceValueOperation::List(_) => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "literal List ValueId {} no tiene Allocate previo en Resource SSA",
                        id.0
                    ),
                ));
            }
            crate::resource_ir::ResourceValueOperation::Bool(value) => {
                self.output.push_str(&format!(
                    "    {} = {};\n",
                    ssa_name(id),
                    if value { "true" } else { "false" }
                ));
            }
            crate::resource_ir::ResourceValueOperation::I64(value) => {
                self.output
                    .push_str(&format!("    {} = INT64_C({});\n", ssa_name(id), value));
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name)
                if name == "unit" && expression.ty == Type::Unit =>
            {
                self.output
                    .push_str(&format!("    {} = (lg_unit)0;\n", ssa_name(id)));
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name)
                if name == "None" && is_supported_option(&expression.ty) =>
            {
                self.output.push_str(&format!(
                    "    {} = ({} ){{0}};\n",
                    ssa_name(id),
                    c_owned_type(&expression.ty, None)
                        .ok_or_else(|| err(&self.source.name, "None sin tipo C"))?
                ));
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name) => {
                let enum_name = type_mangle(&expression.ty)
                    .ok_or_else(|| err(&self.source.name, "símbolo enum sin tipo concreto"))?;
                let layout = self
                    .layouts
                    .iter()
                    .find(|layout| layout.name == enum_name)
                    .ok_or_else(|| err(&self.source.name, "símbolo enum sin layout concreto"))?;
                let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } = &layout.kind
                else {
                    return Err(err(&self.source.name, "símbolo no pertenece a enum"));
                };
                if !variants
                    .iter()
                    .any(|variant| variant.name == *name && variant.fields.is_empty())
                {
                    return Err(err(
                        &self.source.name,
                        format!("variante sin payload {} no verificada", name),
                    ));
                }
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output.push_str(&format!(
                    "    {} = (lg_{}){{ .tag = lg_{}_T_{} }};\n",
                    destination,
                    enum_name,
                    enum_name,
                    ident(&name)
                ));
            }
            crate::resource_ir::ResourceValueOperation::Field { .. } => {
                let (local, fields) = self.local_field_path(id).ok_or_else(|| {
                    err(
                        &self.source.name,
                        "lectura de campo requiere una proyección local",
                    )
                })?;
                let source = format!(
                    "{}.{}",
                    self.local_access(local),
                    fields
                        .iter()
                        .map(|field| format!("f_{}", ident(field)))
                        .collect::<Vec<_>>()
                        .join(".")
                );
                match expression.ty {
                    Type::Bool | Type::I64 => {
                        self.output
                            .push_str(&format!("    {} = {};\n", ssa_name(id), source))
                    }
                    Type::String
                        if expression.access == crate::resource_ir::ResourceAccess::Read => {}
                    Type::Vega {
                        ownership: crate::verified_ir::ValueOwnership::Owned,
                        ..
                    } if expression.access == crate::resource_ir::ResourceAccess::Read
                        && is_nominal_owned_type(&expression.ty) =>
                    {
                        // Intermediate struct projections are addressed directly through
                        // local_field_path by their eventual field read or move.
                    }
                    _ => {
                        return Err(err(
                            &self.source.name,
                            format!("lectura de campo no soportada: {:?}", expression.ty),
                        ))
                    }
                }
            }
            crate::resource_ir::ResourceValueOperation::Local(local) => {
                let (ty, mode) = self.local_type(local)?;
                match ty {
                    Type::String
                        if expression.access == crate::resource_ir::ResourceAccess::Own =>
                    {
                        if mode == Some(ParamMode::Read) {
                            return Err(err(
                                &self.source.name,
                                "no se puede mover un parámetro String read",
                            ));
                        }
                        let source = if let Some(pending) = self
                            .pending_moves
                            .get_mut(&local)
                            .and_then(|moves| moves.pop())
                        {
                            pending
                        } else {
                            if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                                *self.completed_moves.entry(local).or_default() += 1;
                            }
                            local_name(local)
                        };
                        if c_has_active_state(ty) {
                            self.output.push_str(&format!(
                                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                                source, self.source.name, source
                            ));
                        }
                        self.output.push_str(&format!(
                            "    {} = lg_owned_str_move(&{});\n",
                            ssa_name(id),
                            source
                        ));
                    }
                    Type::String => return Ok(()),
                    Type::Resource(_)
                    | Type::Vega {
                        ownership: crate::verified_ir::ValueOwnership::Owned,
                        ..
                    } if expression.access == crate::resource_ir::ResourceAccess::Own => {
                        if mode == Some(ParamMode::Read) {
                            return Err(err(
                                &self.source.name,
                                "no se puede mover un parámetro read",
                            ));
                        }
                        let move_symbol = c_move_symbol(ty).ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!("tipo propietario sin move C: {:?}", ty),
                            )
                        })?;
                        let source = if let Some(pending) = self
                            .pending_moves
                            .get_mut(&local)
                            .and_then(|moves| moves.pop())
                        {
                            pending
                        } else {
                            if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                                *self.completed_moves.entry(local).or_default() += 1;
                            }
                            local_name(local)
                        };
                        self.output.push_str(&format!(
                            "    {} = {}(&{});\n",
                            ssa_name(id),
                            move_symbol,
                            source
                        ));
                    }
                    Type::Resource(_)
                    | Type::Vega {
                        ownership: crate::verified_ir::ValueOwnership::Owned,
                        ..
                    } => return Ok(()),
                    Type::Bool => self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        self.local_access(local)
                    )),
                    Type::I64 => self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        self.local_access(local)
                    )),
                    ty if is_option_i64(ty) => self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        local_name(local)
                    )),
                    ty if is_supported_option(ty) => self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        local_name(local)
                    )),
                    _ => {
                        return Err(err(
                            &self.source.name,
                            format!("lectura de local no soportada: {:?}", ty),
                        ))
                    }
                }
            }
            crate::resource_ir::ResourceValueOperation::Binary { op, left, right } => {
                let left_expr = self.expression(left)?.clone();
                let right_expr = self.expression(right)?.clone();
                if expression.ty == Type::String && op == FrontendBinaryOp::Add {
                    let left_view = self.view_expression(left)?;
                    let right_view = self.view_expression(right)?;
                    let owner = self.owner_for(id, &Type::String)?;
                    let joined = format!("joined_{}", id.0);
                    self.output.push_str(&format!(
                        "    if (!lg_try_str_concat({}, {}, &{})) lg_panic(\"fallo al concatenar String\");\n",
                        left_view, right_view, joined
                    ));
                    let destination = self
                        .value_slots
                        .get(&id)
                        .copied()
                        .map(local_name)
                        .unwrap_or_else(|| ssa_name(id));
                    self.output.push_str(&format!(
                        "    {} = lg_owned_str_init({}, {}u, {}u, {}u);\n",
                        destination,
                        joined,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                } else if left_expr.ty == Type::String
                    && right_expr.ty == Type::String
                    && matches!(op, FrontendBinaryOp::Eq | FrontendBinaryOp::Ne)
                {
                    let left_view = self.view_expression(left)?;
                    let right_view = self.view_expression(right)?;
                    let comparator = format!("lg_str_eq({}, {})", left_view, right_view);
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        if op == FrontendBinaryOp::Eq {
                            comparator
                        } else {
                            format!("!{}", comparator)
                        }
                    ));
                } else if left_expr.ty == Type::Bool && right_expr.ty == Type::Bool {
                    if !matches!(op, FrontendBinaryOp::And | FrontendBinaryOp::Or) {
                        return Err(err(
                            &self.source.name,
                            "operador Bool no soportado en Resource SSA C",
                        ));
                    }
                    self.emit_expression(left)?;
                    self.emit_expression(right)?;
                    let operator = if op == FrontendBinaryOp::And {
                        "&&"
                    } else {
                        "||"
                    };
                    self.output.push_str(&format!(
                        "    {} = ssa_{} {} ssa_{};\n",
                        ssa_name(id),
                        left.0,
                        operator,
                        right.0
                    ));
                } else if left_expr.ty == Type::I64 && right_expr.ty == Type::I64 {
                    self.emit_expression(left)?;
                    self.emit_expression(right)?;
                    match op {
                        FrontendBinaryOp::Add | FrontendBinaryOp::Sub | FrontendBinaryOp::Mul => {
                            let builtin = match op {
                                FrontendBinaryOp::Add => "__builtin_add_overflow",
                                FrontendBinaryOp::Sub => "__builtin_sub_overflow",
                                FrontendBinaryOp::Mul => "__builtin_mul_overflow",
                                _ => unreachable!(),
                            };
                            self.output.push_str(&format!(
                                "    if ({}(ssa_{}, ssa_{}, &{})) lg_panic(\"desbordamiento aritmetico Int\");\n",
                                builtin, left.0, right.0, ssa_name(id)
                            ));
                        }
                        FrontendBinaryOp::Div | FrontendBinaryOp::Rem => {
                            let operator = if op == FrontendBinaryOp::Div {
                                "/"
                            } else {
                                "%"
                            };
                            self.output.push_str(&format!(
                                "    if (ssa_{} == 0 || (ssa_{} == INT64_MIN && ssa_{} == -1)) lg_panic(\"division Int invalida\");\n    {} = ssa_{} {} ssa_{};\n",
                                right.0, left.0, right.0, ssa_name(id), left.0, operator, right.0
                            ));
                        }
                        FrontendBinaryOp::Eq
                        | FrontendBinaryOp::Ne
                        | FrontendBinaryOp::Lt
                        | FrontendBinaryOp::Le
                        | FrontendBinaryOp::Gt
                        | FrontendBinaryOp::Ge => {
                            let operator = match op {
                                FrontendBinaryOp::Eq => "==",
                                FrontendBinaryOp::Ne => "!=",
                                FrontendBinaryOp::Lt => "<",
                                FrontendBinaryOp::Le => "<=",
                                FrontendBinaryOp::Gt => ">",
                                FrontendBinaryOp::Ge => ">=",
                                _ => unreachable!(),
                            };
                            self.output.push_str(&format!(
                                "    {} = ssa_{} {} ssa_{};\n",
                                ssa_name(id),
                                left.0,
                                operator,
                                right.0
                            ));
                        }
                        _ => {
                            return Err(err(
                                &self.source.name,
                                "operador Int no soportado en Resource SSA C",
                            ))
                        }
                    }
                } else {
                    return Err(err(
                        &self.source.name,
                        "operación Binary no soportada en Resource SSA C",
                    ));
                }
            }
            crate::resource_ir::ResourceValueOperation::Index { base, index } => {
                let base_type = self.expression(base)?.ty.clone();
                if let Some((key_type, value_type)) = map_types(&base_type) {
                    if !is_supported_map(&base_type)
                        || self.expression(index)?.ty != *key_type
                        || expression.ty != *value_type
                        || !matches!(value_type, Type::I64 | Type::Bool | Type::String)
                    {
                        return Err(err(
                            &self.source.name,
                            "indexación Map requiere clave verificada y payload Copy Int/Bool",
                        ));
                    }
                    if *value_type == Type::String {
                        return Err(err(
                            &self.source.name,
                            "Map[String payload].index solo se materializa como vista read",
                        ));
                    }
                    let map = self.map_view_expression(base)?;
                    let key = if *key_type == Type::String {
                        self.view_expression(index)?
                    } else {
                        self.emit_expression(index)?;
                        ssa_name(index)
                    };
                    let map_name = map_mangle(&base_type)
                        .ok_or_else(|| err(&self.source.name, "Map sin especialización C"))?;
                    self.output.push_str(&format!(
                        "    {} = *lg_{}_at({}, {});\n",
                        ssa_name(id),
                        map_name,
                        map,
                        key
                    ));
                } else if !is_list_i64(&base_type)
                    || self.expression(index)?.ty != Type::I64
                    || expression.ty != Type::I64
                {
                    return Err(err(
                        &self.source.name,
                        "indexación C requiere List[Int] e índice Int",
                    ));
                } else {
                    self.emit_expression(index)?;
                    let view = self.list_view_expression(base)?;
                    self.output.push_str(&format!(
                        "    {} = lg_list_i64_at({}, ssa_{});\n",
                        ssa_name(id),
                        view,
                        index.0
                    ));
                }
            }
            crate::resource_ir::ResourceValueOperation::Call {
                callee,
                arguments,
                receiver_mode,
                argument_modes,
                expected_argument_types,
            } => {
                if let crate::resource_ir::ResourceCallable::Method { receiver, name } = callee {
                    let receiver_type = self.expression(receiver)?.ty.clone();
                    let external_method =
                        external_method_name(self.external_calls, &receiver_type, &name);
                    let user_method = match &receiver_type {
                        Type::Vega { head, .. } => {
                            let method_name = format!("{}.{}", head, name);
                            self.functions
                                .contains_key(&method_name)
                                .then_some(method_name)
                        }
                        _ => None,
                    };
                    let is_net_method = match (&receiver_type, name.as_str()) {
                        (Type::Vega { head, .. }, "accept") => head == "Listener",
                        (Type::Vega { head, .. }, "read_request" | "respond") => head == "Conn",
                        _ => false,
                    };
                    if is_net_method {
                        if receiver_mode != Some(ParamMode::Mut) {
                            return Err(err(
                                &self.source.name,
                                "métodos net de estado requieren self mut verificado",
                            ));
                        }
                        self.emit_net_method(id, receiver, &name, &arguments)?;
                    } else if let Some(external_name) = external_method {
                        let receiver_mode = receiver_mode.ok_or_else(|| {
                            err(
                                &self.source.name,
                                "método externo sin modo de receptor verificado",
                            )
                        })?;
                        if !is_nominal_owned_type(&receiver_type)
                            || arguments.len() != argument_modes.len()
                            || arguments.len() != expected_argument_types.len()
                        {
                            return Err(err(
                                &self.source.name,
                                "firma de método externo no coincide con el handle opaco",
                            ));
                        }
                        let receiver_argument = match receiver_mode {
                            ParamMode::Own => self.owned_expression(receiver)?,
                            ParamMode::Mut => {
                                let crate::resource_ir::ResourceValueOperation::Local(local) =
                                    self.expression(receiver)?.kind
                                else {
                                    return Err(err(
                                        &self.source.name,
                                        "receptor mut externo requiere handle local",
                                    ));
                                };
                                format!("&{}", local_name(local))
                            }
                            ParamMode::Read => match self.expression(receiver)?.kind {
                                crate::resource_ir::ResourceValueOperation::Local(local) => {
                                    local_name(local)
                                }
                                _ => {
                                    self.emit_expression(receiver)?;
                                    ssa_name(receiver)
                                }
                            },
                        };
                        let mut call_args = vec![receiver_argument];
                        for ((argument, expected), mode) in arguments
                            .iter()
                            .zip(expected_argument_types.iter())
                            .zip(argument_modes.iter())
                        {
                            let actual = &self.expression(*argument)?.ty;
                            if actual != expected {
                                return Err(err(
                                    &self.source.name,
                                    "argumento de método externo incompatible con firma verificada",
                                ));
                            }
                            let c_argument = match mode {
                                ParamMode::Own
                                    if actual.is_resource()
                                        || matches!(
                                            actual,
                                            Type::String
                                                | Type::Vega {
                                                    ownership:
                                                        crate::verified_ir::ValueOwnership::Owned,
                                                    ..
                                                }
                                        ) =>
                                {
                                    self.owned_expression(*argument)?
                                }
                                ParamMode::Read if *actual == Type::String => {
                                    let view = format!("ffi_view_{}", argument.0);
                                    let source = self.view_expression(*argument)?;
                                    self.output
                                        .push_str(&format!("    lg_str {} = {};\n", view, source));
                                    format!(
                                        "(lg_str_view){{ .ptr = {}.ptr, .len = {}.len }}",
                                        view, view
                                    )
                                }
                                ParamMode::Mut => {
                                    let (local, fields) =
                                        self.local_field_path(*argument).ok_or_else(|| {
                                            err(
                                                &self.source.name,
                                                "argumento mut externo requiere lugar local",
                                            )
                                        })?;
                                    format!(
                                        "&({}{})",
                                        self.local_access(local),
                                        fields
                                            .iter()
                                            .map(|field| format!(".f_{}", ident(field)))
                                            .collect::<String>()
                                    )
                                }
                                _ => {
                                    self.emit_expression(*argument)?;
                                    ssa_name(*argument)
                                }
                            };
                            call_args.push(c_argument);
                        }
                        let invocation = format!(
                            "{}({})",
                            external_symbol(&external_name),
                            call_args.join(", ")
                        );
                        if expression.ty == Type::Unit {
                            self.output.push_str(&format!("    {} ;\n", invocation));
                        } else {
                            let destination = self
                                .value_slots
                                .get(&id)
                                .copied()
                                .map(local_name)
                                .unwrap_or_else(|| ssa_name(id));
                            self.output
                                .push_str(&format!("    {} = {};\n", destination, invocation));
                        }
                    } else if let Some(method_name) = user_method {
                        let function = self
                            .functions
                            .get(&method_name)
                            .ok_or_else(|| err(&self.source.name, "método concreto ausente"))?;
                        let symbol = self.symbols.get(&method_name).ok_or_else(|| {
                            err(&self.source.name, "símbolo de método concreto ausente")
                        })?;
                        if function.params.len() != arguments.len() + 1 {
                            return Err(err(
                                &self.source.name,
                                format!("aridad no coincide para {}", method_name),
                            ));
                        }
                        let mut call_args = Vec::with_capacity(arguments.len() + 1);
                        call_args.push(
                            match function.params.first().map(|parameter| parameter.mode) {
                                Some(ParamMode::Own) if is_nominal_owned_type(&receiver_type) => {
                                    self.owned_expression(receiver)?
                                }
                                Some(ParamMode::Read) if is_nominal_owned_type(&receiver_type) => {
                                    self.nominal_read_argument(receiver)?
                                }
                                _ => {
                                    self.emit_expression(receiver)?;
                                    ssa_name(receiver)
                                }
                            },
                        );
                        for argument in arguments {
                            self.emit_expression(argument)?;
                            call_args.push(ssa_name(argument));
                        }
                        let invocation = format!("{}({})", symbol, call_args.join(", "));
                        if expression.ty == Type::Unit {
                            self.output.push_str(&format!("    {};\n", invocation));
                        } else {
                            let destination = self
                                .value_slots
                                .get(&id)
                                .copied()
                                .map(local_name)
                                .unwrap_or_else(|| ssa_name(id));
                            self.output
                                .push_str(&format!("    {} = {};\n", destination, invocation));
                        }
                    } else if receiver_type == Type::String && name == "len" && arguments.is_empty()
                    {
                        if expression.ty != Type::I64 {
                            return Err(err(&self.source.name, "String.len() debe retornar Int"));
                        }
                        let view = self.view_expression(receiver)?;
                        self.output
                            .push_str(&format!("    {} = {}.len;\n", ssa_name(id), view));
                    } else if name == "to_int"
                        && (receiver_type == Type::String
                            || matches!(&receiver_type, Type::Vega { head, .. } if head == "str"))
                    {
                        if !arguments.is_empty()
                            || !matches!(result_types(&expression.ty), Some((Type::I64, error)) if is_error_type(error))
                        {
                            return Err(err(
                                &self.source.name,
                                "to_int requiere cero argumentos y retorna Result[Int, Error]",
                            ));
                        }
                        let result_name = type_mangle(&expression.ty)
                            .ok_or_else(|| err(&self.source.name, "Result de to_int sin tipo C"))?;
                        let destination = self
                            .value_slots
                            .get(&id)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(id));
                        let text = self.view_expression(receiver)?;
                        self.output.push_str(&format!(
                            "    {{ int64_t parsed_{} = 0; lg_Error parse_error_{} = {{0}}; if (lg_str_to_int({}, &parsed_{}, &parse_error_{})) {{ {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = parsed_{} }} }}; }} else {{ {} = (lg_{}){{ .ok = false, .as = {{ .err_v = parse_error_{} }} }}; }} }}\n",
                            id.0, id.0, text, id.0, id.0, destination, result_name, id.0,
                            destination, result_name, id.0
                        ));
                    } else if result_types(&receiver_type).is_some() {
                        self.emit_result_method(id, receiver, &name, &arguments, &expression.ty)?;
                    } else if is_option_i64(&self.expression(receiver)?.ty) {
                        self.emit_option_i64_method(
                            id,
                            receiver,
                            &name,
                            &arguments,
                            &expression.ty,
                        )?;
                    } else if option_payload_type(&self.expression(receiver)?.ty).is_some() {
                        self.emit_owned_option_method(
                            id,
                            receiver,
                            &name,
                            &arguments,
                            &expression.ty,
                        )?;
                    } else if is_list_string(&self.expression(receiver)?.ty) {
                        self.emit_list_string_method(
                            id,
                            receiver,
                            &name,
                            &arguments,
                            &expression.ty,
                        )?;
                    } else if is_supported_list(&self.expression(receiver)?.ty)
                        && !is_list_i64(&self.expression(receiver)?.ty)
                        && !is_list_string(&self.expression(receiver)?.ty)
                    {
                        self.emit_generic_list_method(
                            id,
                            receiver,
                            &name,
                            &arguments,
                            &expression.ty,
                        )?;
                    } else {
                        self.emit_list_method(id, receiver, &name, &arguments, &expression.ty)?;
                    }
                } else {
                    let crate::resource_ir::ResourceCallable::Named(name) = callee else {
                        return Err(err(
                            &self.source.name,
                            "solo se admiten llamadas directas verificadas en Resource SSA C",
                        ));
                    };
                    let enum_variant = match &expression.ty {
                        Type::Vega { .. } => self.layouts.iter().find_map(|layout| {
                            (layout.name == type_mangle(&expression.ty)?)
                                .then(|| match &layout.kind {
                                    crate::verified_ir::FrontendTypeLayoutKind::Enum {
                                        variants,
                                    } => variants
                                        .iter()
                                        .find(|variant| variant.name == name)
                                        .cloned(),
                                    _ => None,
                                })
                                .flatten()
                        }),
                        _ => None,
                    };
                    if let Some(variant) = enum_variant {
                        if variant.fields.len() != arguments.len() {
                            return Err(err(
                                &self.source.name,
                                format!(
                                    "variante {} recibe {} campos, recibió {}",
                                    name,
                                    variant.fields.len(),
                                    arguments.len()
                                ),
                            ));
                        }
                        let enum_name = type_mangle(&expression.ty)
                            .ok_or_else(|| err(&self.source.name, "enum sin nombre C"))?;
                        let mut fields = Vec::new();
                        for (index, (field, argument)) in
                            variant.fields.iter().zip(arguments).enumerate()
                        {
                            let expected =
                                layout_type_resource_type(&field.ty).ok_or_else(|| {
                                    err(&self.source.name, "payload enum sin tipo concreto")
                                })?;
                            if self.expression(argument)?.ty != expected {
                                return Err(err(&self.source.name, "payload de enum incompatible"));
                            }
                            let value = if expected.is_resource() {
                                self.owned_expression(argument)?
                            } else {
                                self.emit_expression(argument)?;
                                ssa_name(argument)
                            };
                            fields.push(format!(".f{} = {}", index, value));
                        }
                        let destination = self
                            .value_slots
                            .get(&id)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(id));
                        self.output.push_str(&format!(
                            "    {} = (lg_{}){{ .tag = lg_{}_T_{}, .as.{} = {{ {} }} }};\n",
                            destination,
                            enum_name,
                            enum_name,
                            ident(&name),
                            ident(&name),
                            fields.join(", ")
                        ));
                    } else if name == "Some" && is_supported_option(&expression.ty) {
                        let Some(payload) = option_payload_type(&expression.ty) else {
                            return Err(err(&self.source.name, "Some sin payload concreto"));
                        };
                        if arguments.len() != 1 || self.expression(arguments[0])?.ty != *payload {
                            return Err(err(
                                &self.source.name,
                                "Some requiere exactamente el payload tipado",
                            ));
                        }
                        let argument = arguments[0];
                        let value = if payload.is_resource() {
                            self.owned_expression(argument)?
                        } else {
                            self.emit_expression(argument)?;
                            ssa_name(argument)
                        };
                        let cty = c_owned_type(&expression.ty, None)
                            .ok_or_else(|| err(&self.source.name, "Option sin representación C"))?;
                        let destination = self
                            .value_slots
                            .get(&id)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(id));
                        self.output.push_str(&format!(
                            "    {} = ({}){{ .is_some = true, .value = {} }};\n",
                            destination, cty, value
                        ));
                    } else if name == "print" {
                        if arguments.len() != 1 {
                            return Err(err(
                                &self.source.name,
                                "print requiere exactamente un argumento",
                            ));
                        }
                        let argument = arguments[0];
                        let argument_type = &self.expression(argument)?.ty;
                        let call = match argument_type {
                            Type::String => {
                                format!("lg_print_str({})", self.view_expression(argument)?)
                            }
                            Type::Bool => {
                                self.emit_expression(argument)?;
                                format!("lg_print_bool(ssa_{})", argument.0)
                            }
                            Type::I64 => {
                                self.emit_expression(argument)?;
                                format!("lg_print_int(ssa_{})", argument.0)
                            }
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "tipo de print no soportado en Resource SSA C",
                                ))
                            }
                        };
                        self.output.push_str(&format!("    {};\n", call));
                    } else if name == "to_string" {
                        if arguments.len() != 1 || expression.ty != Type::String {
                            return Err(err(
                                &self.source.name,
                                "to_string requiere un argumento y retorna String",
                            ));
                        }
                        let argument = arguments[0];
                        let argument_type = self.expression(argument)?.ty.clone();
                        let converted =
                            match argument_type {
                                Type::String => {
                                    format!("lg_clone_str({})", self.view_expression(argument)?)
                                }
                                Type::Bool => {
                                    self.emit_expression(argument)?;
                                    format!("lg_clone_str(lg_bool_to_str(ssa_{}))", argument.0)
                                }
                                Type::I64 => {
                                    self.emit_expression(argument)?;
                                    format!("lg_int_to_str(ssa_{})", argument.0)
                                }
                                _ => return Err(err(
                                    &self.source.name,
                                    "to_string solo admite String, Bool e Int en Resource SSA C",
                                )),
                            };
                        let owner = self.owner_for(id, &expression.ty)?;
                        let destination = self
                            .value_slots
                            .get(&id)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(id));
                        self.output.push_str(&format!(
                            "    {} = lg_owned_str_init({}, {}u, {}u, {}u);\n",
                            destination,
                            converted,
                            owner.function,
                            owner.index,
                            owner_kind(owner.kind)
                        ));
                    } else if name == "error" {
                        if arguments.len() != 1
                            || !is_error_type(&expression.ty)
                            || self.expression(arguments[0])?.ty != Type::String
                        {
                            return Err(err(
                                &self.source.name,
                                "error requiere un String y retorna Error",
                            ));
                        }
                        let message = self.view_expression(arguments[0])?;
                        let destination = self
                            .value_slots
                            .get(&id)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(id));
                        self.output.push_str(&format!(
                            "    {} = lg_error(lg_clone_str({}));\n",
                            destination, message
                        ));
                    } else if matches!(
                        name.as_str(),
                        "fs.exists"
                            | "fs.read_to_string"
                            | "fs.write"
                            | "fs::exists"
                            | "fs::read_to_string"
                            | "fs::write"
                    ) {
                        let destination = self
                            .value_slots
                            .get(&id)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(id));
                        match name.as_str() {
                            "fs.exists" | "fs::exists" => {
                                if arguments.len() != 1 || expression.ty != Type::Bool {
                                    return Err(err(
                                        &self.source.name,
                                        "fs.exists requiere una ruta y retorna Bool",
                                    ));
                                }
                                let path = self.view_expression(arguments[0])?;
                                self.output.push_str(&format!(
                                    "    {} = lg_fs_exists({});\n",
                                    destination, path
                                ));
                            }
                            "fs.read_to_string" | "fs::read_to_string" => {
                                if arguments.len() != 1
                                    || !matches!(
                                        result_types(&expression.ty),
                                        Some((Type::String, error)) if is_error_type(error)
                                    )
                                {
                                    return Err(err(
                                        &self.source.name,
                                        "fs.read_to_string requiere Result[String, Error]",
                                    ));
                                }
                                let path = self.view_expression(arguments[0])?;
                                let owner = self.owner_for(id, &expression.ty)?;
                                let result_name = type_mangle(&expression.ty).ok_or_else(|| {
                                    err(&self.source.name, "Result fs sin tipo C")
                                })?;
                                let output_value = format!("fs_output_{}", id.0);
                                let error_value = format!("fs_error_{}", id.0);
                                self.output.push_str(&format!(
                                    "    lg_str {} = {{0}};\n    lg_Error {} = {{0}};\n    if (lg_fs_read_to_string({}, &{}, &{})) {{\n        {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = lg_owned_str_init({}, {}u, {}u, {}u) }} }};\n    }} else {{\n        {} = (lg_{}){{ .ok = false, .as = {{ .err_v = lg_move_Error(&{}) }} }};\n    }}\n",
                                    output_value,
                                    error_value,
                                    path,
                                    output_value,
                                    error_value,
                                    destination,
                                    result_name,
                                    output_value,
                                    owner.function,
                                    owner.index,
                                    owner_kind(owner.kind),
                                    destination,
                                    result_name,
                                    error_value
                                ));
                            }
                            "fs.write" | "fs::write" => {
                                if arguments.len() != 2
                                    || !matches!(
                                        result_types(&expression.ty),
                                        Some((Type::Unit, error)) if is_error_type(error)
                                    )
                                {
                                    return Err(err(
                                        &self.source.name,
                                        "fs.write requiere ruta/contenido y retorna Result[Unit, Error]",
                                    ));
                                }
                                let path = self.view_expression(arguments[0])?;
                                let data = self.view_expression(arguments[1])?;
                                let error_value = format!("fs_error_{}", id.0);
                                let result_name = type_mangle(&expression.ty).ok_or_else(|| {
                                    err(&self.source.name, "Result fs sin tipo C")
                                })?;
                                self.output.push_str(&format!(
                                    "    lg_Error {} = {{0}};\n    if (lg_fs_write({}, {}, &{})) {{\n        {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = 0 }} }};\n    }} else {{\n        {} = (lg_{}){{ .ok = false, .as = {{ .err_v = lg_move_Error(&{}) }} }};\n    }}\n",
                                    error_value,
                                    path,
                                    data,
                                    error_value,
                                    destination,
                                    result_name,
                                    destination,
                                    result_name,
                                    error_value
                                ));
                            }
                            _ => unreachable!(),
                        }
                    } else if matches!(name.as_str(), "net.listen" | "net::listen") {
                        let crate::resource_ir::ResourceValueOperation::Call {
                            argument_modes,
                            expected_argument_types,
                            ..
                        } = &self.expression(id)?.kind
                        else {
                            unreachable!()
                        };
                        if arguments.len() != 2
                            || argument_modes.as_slice() != [ParamMode::Read, ParamMode::Read]
                            || expected_argument_types.as_slice() != [Type::String, Type::I64]
                            || !matches!(result_types(&expression.ty), Some((Type::Vega { head, .. }, error)) if head == "Listener" && is_error_type(error))
                        {
                            return Err(err(
                                &self.source.name,
                                "net.listen no coincide con contracts/externals.vgc",
                            ));
                        }
                        let host = self.view_expression(arguments[0])?;
                        self.emit_expression(arguments[1])?;
                        let error_value = format!("net_error_{}", id.0);
                        let listener = format!("net_listener_{}", id.0);
                        let result_name = type_mangle(&expression.ty).ok_or_else(|| {
                            err(&self.source.name, "net.listen Result sin tipo C")
                        })?;
                        let destination = self
                            .value_slots
                            .get(&id)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(id));
                        self.output.push_str(&format!(
                            "    lg_Listener {} = {{ .fd = -1 }}; lg_Error {} = {{0}}; if (lg_net_listen({}, ssa_{}, &{}, &{})) {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = {} }} }}; else {} = (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                            listener, error_value, host, arguments[1].0, listener, error_value,
                            destination, result_name, listener, destination, result_name, error_value
                        ));
                    } else if self.external_calls.contains(&name) {
                        let crate::resource_ir::ResourceValueOperation::Call {
                            argument_modes,
                            expected_argument_types,
                            ..
                        } = &self.expression(id)?.kind
                        else {
                            unreachable!()
                        };
                        if arguments.len() != expected_argument_types.len()
                            || arguments.len() != argument_modes.len()
                        {
                            return Err(err(
                                &self.source.name,
                                format!("firma externa incompleta para {}", name),
                            ));
                        }
                        let mut args = Vec::new();
                        for ((argument, expected), mode) in arguments
                            .iter()
                            .zip(expected_argument_types)
                            .zip(argument_modes)
                        {
                            let actual = &self.expression(*argument)?.ty;
                            if *actual == Type::String {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => {
                                        let view = format!("ffi_view_{}", argument.0);
                                        let source = self.view_expression(*argument)?;
                                        self.output.push_str(&format!(
                                            "    lg_str {} = {};\n",
                                            view, source
                                        ));
                                        format!(
                                            "(lg_str_view){{ .ptr = {}.ptr, .len = {}.len }}",
                                            view, view
                                        )
                                    }
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro externo String mut no soportado",
                                        ))
                                    }
                                });
                            } else if actual.is_resource() && *mode == ParamMode::Own {
                                args.push(self.owned_expression(*argument)?);
                            } else {
                                if c_owned_type(expected, Some(*mode)).is_none() {
                                    return Err(err(
                                        &self.source.name,
                                        format!(
                                            "tipo de argumento externo no soportado: {:?}",
                                            expected
                                        ),
                                    ));
                                }
                                self.emit_expression(*argument)?;
                                args.push(ssa_name(*argument));
                            }
                        }
                        let specialized = external_generic_symbol(
                            self.external_generics,
                            &name,
                            expected_argument_types,
                            &expression.ty,
                        );
                        if self
                            .external_generics
                            .iter()
                            .any(|declaration| declaration.name == name)
                            && specialized.is_none()
                        {
                            return Err(err(
                                &self.source.name,
                                format!(
                                    "no se pudo especializar extern C {} con tipos verificados",
                                    name
                                ),
                            ));
                        }
                        let symbol = specialized.unwrap_or_else(|| external_symbol(&name));
                        let invocation = format!("{}({})", symbol, args.join(", "));
                        if expression.ty == Type::Unit {
                            self.output.push_str(&format!("    {};\n", invocation));
                        } else {
                            let destination = self
                                .value_slots
                                .get(&id)
                                .copied()
                                .map(local_name)
                                .unwrap_or_else(|| ssa_name(id));
                            self.output
                                .push_str(&format!("    {} = {};\n", destination, invocation));
                        }
                    } else {
                        let callee = self.functions.get(&name).ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!("llamada sin cuerpo Vega verificable: {}", name),
                            )
                        })?;
                        let symbol = self.symbols.get(&name).ok_or_else(|| {
                            err(&self.source.name, format!("símbolo ausente para {}", name))
                        })?;
                        if arguments.len() != callee.params.len() {
                            return Err(err(
                                &self.source.name,
                                format!("aridad no coincide para {}", name),
                            ));
                        }
                        let mut args = Vec::new();
                        for (index, argument) in arguments.iter().enumerate() {
                            let mode = callee.params[index].mode;
                            let arg_ty = &self.expression(*argument)?.ty;
                            if *arg_ty == Type::String {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => self.view_expression(*argument)?,
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro String mut no soportado",
                                        ))
                                    }
                                });
                            } else if is_list_i64(arg_ty) {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => self.list_view_expression(*argument)?,
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro List[Int] mut no soportado",
                                        ))
                                    }
                                });
                            } else if is_supported_map(arg_ty) {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => self.map_view_expression(*argument)?,
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro Map[Int, Int] mut no soportado",
                                        ))
                                    }
                                });
                            } else if is_list_string(arg_ty) {
                                match mode {
                                    ParamMode::Own => args.push(self.owned_expression(*argument)?),
                                    ParamMode::Read => {
                                        args.push(self.list_string_view_expression(*argument)?)
                                    }
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro List[String] mut no soportado",
                                        ))
                                    }
                                }
                            } else if is_supported_result(arg_ty) {
                                if mode != ParamMode::Own {
                                    return Err(err(
                                        &self.source.name,
                                        "Result propietario requiere transferencia own entre funciones",
                                    ));
                                }
                                args.push(self.owned_expression(*argument)?);
                            } else if is_nominal_owned_type(arg_ty) && mode == ParamMode::Mut {
                                let (local, fields) = self.local_field_path(*argument).ok_or_else(|| err(&self.source.name, "argumento mut nominal requiere un lugar local verificado"))?;
                                let place = format!(
                                    "{}{}",
                                    self.local_access(local),
                                    fields
                                        .iter()
                                        .map(|field| format!(".f_{}", ident(field)))
                                        .collect::<String>()
                                );
                                args.push(format!("&({})", place));
                            } else if is_nominal_owned_type(arg_ty) {
                                match mode {
                                    ParamMode::Own => args.push(self.owned_expression(*argument)?),
                                    ParamMode::Read => {
                                        args.push(self.nominal_read_argument(*argument)?)
                                    }
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "llamada mut nominal sin lowering C verificado",
                                        ))
                                    }
                                }
                            } else if mode == ParamMode::Mut
                                && matches!(arg_ty, Type::Bool | Type::I64)
                            {
                                let (local, fields) = self.local_field_path(*argument).ok_or_else(|| err(&self.source.name, "argumento mut escalar requiere un lugar local verificable"))?;
                                let place = format!(
                                    "{}{}",
                                    self.local_access(local),
                                    fields
                                        .iter()
                                        .map(|field| format!(".f_{}", ident(field)))
                                        .collect::<String>()
                                );
                                args.push(format!("&({})", place));
                            } else {
                                self.emit_expression(*argument)?;
                                args.push(ssa_name(*argument));
                            }
                        }
                        let invocation = format!("{}({})", symbol, args.join(", "));
                        match &expression.ty {
                            Type::String => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            ty if is_list_i64(ty) => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            ty if is_supported_map(ty) => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            ty if is_supported_result(ty) => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            ty if is_supported_option(ty) => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            ty if is_nominal_owned_type(ty) => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            Type::Unit => self.output.push_str(&format!("    {};\n", invocation)),
                            Type::Bool => self.output.push_str(&format!(
                                "    {} = {};\n",
                                ssa_name(id),
                                invocation
                            )),
                            Type::I64 => self.output.push_str(&format!(
                                "    {} = {};\n",
                                ssa_name(id),
                                invocation
                            )),
                            other => {
                                return Err(err(
                                    &self.source.name,
                                    format!("retorno de llamada no soportado: {:?}", other),
                                ))
                            }
                        }
                    }
                }
            }
            crate::resource_ir::ResourceValueOperation::Unary { op, operand } => {
                self.emit_expression(operand)?;
                if c_owned_type(&expression.ty, None).is_none() {
                    return Err(err(&self.source.name, "tipo Unary no soportado"));
                }
                match (op, expression.ty) {
                    (crate::verified_ir::UnaryOp::Negate, Type::I64) => self.output.push_str(&format!(
                        "    if (__builtin_sub_overflow(INT64_C(0), ssa_{}, &{})) lg_panic(\"desbordamiento aritmetico Int\");\n",
                        operand.0, ssa_name(id)
                    )),
                    (crate::verified_ir::UnaryOp::Not, Type::Bool) => self.output.push_str(&format!(
                        "    {} = !ssa_{};\n", ssa_name(id), operand.0
                    )),
                    _ => return Err(err(&self.source.name, "combinación Unary no soportada")),
                }
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "expresión no soportada en Resource SSA C: {:?}",
                        expression.kind
                    ),
                ))
            }
        }
        self.emitted.insert(id);
        self.emit_deferred_expression_drops(id)?;
        Ok(())
    }

    fn emit_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        if self.emit_list_allocation(instruction)? {
            return Ok(());
        }
        if self.emit_map_allocation(instruction)? {
            return Ok(());
        }
        if self.emit_allocation(instruction)? {
            return Ok(());
        }
        match instruction {
            ResourceInstruction::ListClone {
                call,
                source,
                owner_slot,
            } => {
                let ty = &self.expression(*call)?.ty;
                if !is_list_i64(ty) || !is_list_i64(&self.expression(*source)?.ty) {
                    return Err(err(
                        &self.source.name,
                        "ListClone requiere List[Int] de entrada y salida",
                    ));
                }
                let owner = self.owner_for(*call, ty)?;
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*call, *slot);
                }
                let destination = self
                    .value_slots
                    .get(call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*call));
                let source_view = self.list_view_expression(*source)?;
                self.output.push_str(&format!(
                    "    {} = lg_owned_list_i64_init(lg_list_i64_clone({}), {}u, {}u, {}u);\n",
                    destination,
                    source_view,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
                self.emitted.insert(*call);
                Ok(())
            }
            ResourceInstruction::MapClone {
                call,
                source,
                owner_slot,
            } => {
                let ty = self.expression(*call)?.ty.clone();
                let source_ty = self.expression(*source)?.ty.clone();
                let valid_call = matches!(
                    &self.expression(*call)?.kind,
                    crate::resource_ir::ResourceValueOperation::Call {
                        callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                        arguments,
                        receiver_mode: Some(ParamMode::Read),
                        ..
                    } if *receiver == *source && name == "clone" && arguments.is_empty()
                );
                if !is_supported_map(&ty) || source_ty != ty || !valid_call {
                    return Err(err(
                        &self.source.name,
                        "MapClone requiere Map propietario con llamada clone read verificada",
                    ));
                }
                let owner = self.owner_for(*call, &ty)?;
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*call, *slot);
                }
                let destination = self
                    .value_slots
                    .get(call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*call));
                let source_view = self.map_view_expression(*source)?;
                let map_name =
                    map_mangle(&ty).ok_or_else(|| err(&self.source.name, "MapClone sin mangle"))?;
                self.output.push_str(&format!(
                    "    {} = lg_owned_{}_init(lg_clone_{}({}), {}u, {}u, {}u);\n",
                    destination,
                    map_name,
                    map_name,
                    source_view,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
                self.emitted.insert(*call);
                Ok(())
            }
            ResourceInstruction::ConstructResult {
                value,
                variant,
                payload,
                owner_slot,
            } => {
                let result_type = self.expression(*value)?.ty.clone();
                let (ok_type, error_type) = result_types(&result_type).ok_or_else(|| {
                    err(
                        &self.source.name,
                        format!("ConstructResult ValueId {} no es Result soportado", value.0),
                    )
                })?;
                let expected = if variant == "Ok" {
                    ok_type
                } else if variant == "Err" {
                    error_type
                } else {
                    return Err(err(
                        &self.source.name,
                        format!("variante Result desconocida: {}", variant),
                    ));
                };
                let actual = &self.expression(*payload)?.ty;
                if actual != expected {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "Result::{} espera {:?}, recibió {:?}",
                            variant, expected, actual
                        ),
                    ));
                }
                let payload_value = if actual.is_resource() {
                    self.owned_expression(*payload)?
                } else {
                    self.emit_expression(*payload)?;
                    ssa_name(*payload)
                };
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*value, *slot);
                }
                let destination = self
                    .value_slots
                    .get(value)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*value));
                let field = if variant == "Ok" { "ok_v" } else { "err_v" };
                self.output.push_str(&format!(
                    "    {} = (lg_{}){{ .ok = {}, .as = {{ .{} = {} }} }};\n",
                    destination,
                    type_mangle(&result_type)
                        .ok_or_else(|| { err(&self.source.name, "Result sin nombre C") })?,
                    if variant == "Ok" { "true" } else { "false" },
                    field,
                    payload_value
                ));
                self.emitted.insert(*value);
                Ok(())
            }
            ResourceInstruction::ConstructStruct {
                value,
                name,
                arguments,
                owner_slot,
            } => {
                let concrete_name = type_mangle(&self.expression(*value)?.ty).ok_or_else(|| {
                    err(&self.source.name, "constructor Struct sin tipo C concreto")
                })?;
                let layout = self
                    .layouts
                    .iter()
                    .find(|layout| layout.name == concrete_name)
                    .ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("constructor Struct '{}' sin layout verificado", name),
                        )
                    })?;
                let crate::verified_ir::FrontendTypeLayoutKind::Struct { fields } = &layout.kind
                else {
                    return Err(err(
                        &self.source.name,
                        format!("constructor '{}' no corresponde a un Struct", name),
                    ));
                };
                if fields.len() != arguments.len() {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "constructor '{}' recibe {} campos, layout requiere {}",
                            name,
                            arguments.len(),
                            fields.len()
                        ),
                    ));
                }
                let mut initializers = Vec::with_capacity(fields.len());
                for (field, argument) in fields.iter().zip(arguments) {
                    let expected = layout_type_resource_type(&field.ty).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo de campo no soportado: {}.{}", name, field.name),
                        )
                    })?;
                    let actual = &self.expression(*argument)?.ty;
                    if actual != &expected {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "campo {}.{} espera {:?}, recibió {:?}",
                                name, field.name, expected, actual
                            ),
                        ));
                    }
                    let initializer = if actual.is_resource() {
                        self.owned_expression(*argument)?
                    } else {
                        self.emit_expression(*argument)?;
                        ssa_name(*argument)
                    };
                    initializers.push(format!(".f_{} = {}", ident(&field.name), initializer));
                }
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*value, *slot);
                }
                let destination = self
                    .value_slots
                    .get(value)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*value));
                self.output.push_str(&format!(
                    "    {} = (lg_{}){{ {} }};\n",
                    destination,
                    concrete_name,
                    initializers.join(", ")
                ));
                self.emitted.insert(*value);
                Ok(())
            }
            ResourceInstruction::ListInsert {
                container,
                element,
                id,
            } => {
                let list_type = self.expression(*container)?.ty.clone();
                let element_type = list_element_type(&list_type).cloned();
                if id.container != *container
                    || id.role != crate::resource_ir::ElementRole::ListValue
                    || !is_supported_list(&list_type)
                    || element_type.as_ref() != Some(&self.expression(*element)?.ty)
                {
                    return Err(err(
                        &self.source.name,
                        "ListInsert no conserva el tipo o la identidad del elemento",
                    ));
                }
                let element_value = if self.expression(*element)?.ty.is_resource() {
                    self.owned_expression(*element)?
                } else {
                    self.emit_expression(*element)?;
                    ssa_name(*element)
                };
                let target = self.list_mut_expression(*container)?;
                self.output.push_str(&format!(
                    "    lg_{}_push({}, {});\n",
                    owned_list_type(&list_type)
                        .ok_or_else(|| {
                            err(&self.source.name, "ListInsert sin instancia C propietaria")
                        })?
                        .trim_start_matches("lg_owned_"),
                    target,
                    element_value
                ));
                Ok(())
            }
            ResourceInstruction::MapInsert {
                container,
                key,
                value,
                key_id,
                value_id,
            } => self.emit_map_insert(*container, *key, *value, *key_id, *value_id),
            ResourceInstruction::MapRead {
                call,
                container,
                operation,
                arguments,
            } => self.emit_map_read(*call, *container, *operation, arguments),
            ResourceInstruction::ListRead {
                call,
                container,
                operation,
                arguments,
                signature,
                ..
            } => {
                let crate::resource_ir::ListReadOperation::Get = operation;
                self.emit_list_method(*call, *container, "get", arguments, &signature.result_type)?;
                self.emitted.insert(*call);
                Ok(())
            }
            ResourceInstruction::MapMutate {
                call,
                container,
                operation,
                arguments,
                inserted_key_id,
                inserted_value_id,
            } => self.emit_map_mutation(
                *call,
                *container,
                *operation,
                arguments,
                *inserted_key_id,
                *inserted_value_id,
            ),
            ResourceInstruction::BindPattern { source, local } => {
                let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] =
                    source.projections.as_slice()
                else {
                    return Err(err(
                        &self.source.name,
                        format!("proyección BindPattern Result no soportada: {:?}", source),
                    ));
                };
                let owner_type = self.local_type(source.local)?.0;
                let option_payload = option_payload_type(owner_type).cloned();
                let (payload_type, source_value) = if let Some(payload_type) = option_payload {
                    if variant != "Some" {
                        return Err(err(
                            &self.source.name,
                            "BindPattern de Option requiere Some",
                        ));
                    }
                    (
                        payload_type,
                        format!("{}.value", self.local_access(source.local)),
                    )
                } else if let Some((ok_type, error_type)) = result_types(owner_type) {
                    let payload_type = match variant.as_str() {
                        "Ok" => ok_type,
                        "Err" => error_type,
                        _ => {
                            return Err(err(
                                &self.source.name,
                                format!("variante Result desconocida: {variant}"),
                            ))
                        }
                    };
                    (
                        payload_type.clone(),
                        format!(
                            "{}.as.{}_v",
                            self.local_access(source.local),
                            if variant == "Ok" { "ok" } else { "err" }
                        ),
                    )
                } else {
                    let enum_name = type_mangle(owner_type).ok_or_else(|| {
                        err(&self.source.name, "BindPattern requiere enum tipado")
                    })?;
                    let layout = self
                        .layouts
                        .iter()
                        .find(|layout| layout.name == enum_name)
                        .ok_or_else(|| err(&self.source.name, "BindPattern enum sin layout"))?;
                    let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } =
                        &layout.kind
                    else {
                        return Err(err(&self.source.name, "BindPattern requiere layout enum"));
                    };
                    let enum_variant = variants
                        .iter()
                        .find(|item| item.name == *variant)
                        .ok_or_else(|| err(&self.source.name, "BindPattern enum sin variante"))?;
                    let field = enum_variant
                        .fields
                        .first()
                        .ok_or_else(|| err(&self.source.name, "BindPattern enum sin payload"))?;
                    let payload_type = layout_type_resource_type(&field.ty)
                        .ok_or_else(|| err(&self.source.name, "BindPattern payload no concreto"))?;
                    (
                        payload_type,
                        format!(
                            "{}.as.{}.f0",
                            self.local_access(source.local),
                            ident(variant)
                        ),
                    )
                };
                if self.local_type(*local)?.0 != &payload_type {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "binding {} no coincide con payload Result::{variant}",
                            local.0
                        ),
                    ));
                }
                let source_value = if let Some(registered_move) = self
                    .pending_moves
                    .get_mut(&source.local)
                    .and_then(|moves| moves.pop())
                {
                    if registered_move != source_value {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "BindPattern Result no coincide con MoveOwner: {} != {}",
                                registered_move, source_value
                            ),
                        ));
                    }
                    registered_move
                } else {
                    source_value
                };
                if payload_type.is_resource() {
                    let move_symbol = c_move_symbol(&payload_type)
                        .ok_or_else(|| err(&self.source.name, "payload Result sin movimiento C"))?;
                    self.output.push_str(&format!(
                        "    {} = {}(&{});\n",
                        local_name(*local),
                        move_symbol,
                        source_value
                    ));
                    if option_payload_type(owner_type).is_some() {
                        self.output.push_str(&format!(
                            "    {}.is_some = false;\n",
                            local_name(source.local)
                        ));
                    }
                } else {
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        source_value
                    ));
                }
                Ok(())
            }
            ResourceInstruction::AssignPlace { target, value } => {
                let target_expression = self.expression(*target)?.clone();
                if matches!(
                    &target_expression.kind,
                    crate::resource_ir::ResourceValueOperation::Field { .. }
                ) {
                    let (local, fields) = self.local_field_path(*target).ok_or_else(|| {
                        err(
                            &self.source.name,
                            "asignación de campo requiere una proyección local",
                        )
                    })?;
                    let destination = format!(
                        "{}.{}",
                        local_name(local),
                        fields
                            .iter()
                            .map(|field| format!("f_{}", ident(field)))
                            .collect::<Vec<_>>()
                            .join(".")
                    );
                    let value_type = &self.expression(*value)?.ty;
                    if value_type != &target_expression.ty {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "AssignPlace cambia el tipo del campo {:?} a {:?}",
                                target_expression.ty, value_type
                            ),
                        ));
                    }
                    if target_expression.ty.is_resource() {
                        let transferred = self.owned_expression(*value)?;
                        self.output
                            .push_str(&format!("    {} = {};\n", destination, transferred));
                    } else {
                        self.emit_expression(*value)?;
                        self.output.push_str(&format!(
                            "    {} = {};\n",
                            destination,
                            ssa_name(*value)
                        ));
                    }
                    return Ok(());
                }
                let crate::resource_ir::ResourceValueOperation::Index { base, index } =
                    &target_expression.kind
                else {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignPlace ValueId {} no soportado fuera de List[Int] indexado",
                            target.0
                        ),
                    ));
                };
                let base = *base;
                let index = *index;
                if !is_list_i64(&self.expression(base)?.ty)
                    || self.expression(index)?.ty != Type::I64
                    || self.expression(*value)?.ty != Type::I64
                {
                    return Err(err(
                        &self.source.name,
                        "AssignPlace indexado requiere List[Int], índice Int y valor Int",
                    ));
                }
                self.emit_expression(index)?;
                self.emit_expression(*value)?;
                let list = self.list_mut_expression(base)?;
                self.output.push_str(&format!(
                    "    lg_list_i64_set({}, ssa_{}, ssa_{});\n",
                    list, index.0, value.0
                ));
                Ok(())
            }
            ResourceInstruction::ListMutate {
                call,
                container,
                operation,
                arguments,
                inserted_id,
            } => self.emit_list_mutation(*call, *container, *operation, arguments, *inserted_id),
            ResourceInstruction::ReadOwner { place } => {
                if let [crate::ownership_cfg::Projection::VariantField { variant, index }] =
                    place.projections.as_slice()
                {
                    let root_type = self.local_type(place.local)?.0;
                    let root = self.local_access(place.local);
                    let (field_type, source) = if let Some(payload) = option_payload_type(root_type)
                    {
                        if variant != "Some" || *index != 0 {
                            return Err(err(
                                &self.source.name,
                                "ReadOwner Option con variante/campo inválido",
                            ));
                        }
                        (payload.clone(), format!("{}.value", root))
                    } else if let Some((ok, error)) = result_types(root_type) {
                        if *index != 0 {
                            return Err(err(
                                &self.source.name,
                                "ReadOwner Result con índice inválido",
                            ));
                        }
                        let field = match variant.as_str() {
                            "Ok" => ok,
                            "Err" => error,
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "ReadOwner Result con variante inválida",
                                ))
                            }
                        };
                        (
                            field.clone(),
                            format!(
                                "{}.as.{}_v",
                                root,
                                if variant == "Ok" { "ok" } else { "err" }
                            ),
                        )
                    } else {
                        let layout_name = type_mangle(root_type)
                            .ok_or_else(|| err(&self.source.name, "ReadOwner enum sin tipo C"))?;
                        let layout = self
                            .layouts
                            .iter()
                            .find(|layout| layout.name == layout_name)
                            .ok_or_else(|| err(&self.source.name, "ReadOwner enum sin layout"))?;
                        let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } =
                            &layout.kind
                        else {
                            return Err(err(&self.source.name, "ReadOwner requiere enum"));
                        };
                        let variant_layout = variants
                            .iter()
                            .find(|candidate| candidate.name == *variant)
                            .ok_or_else(|| err(&self.source.name, "ReadOwner enum sin variante"))?;
                        let field =
                            variant_layout.fields.get(*index as usize).ok_or_else(|| {
                                err(&self.source.name, "ReadOwner enum con índice inválido")
                            })?;
                        (
                            layout_type_resource_type(&field.ty).ok_or_else(|| {
                                err(&self.source.name, "ReadOwner payload no concreto")
                            })?,
                            format!("{}.as.{}.f{}", root, ident(variant), index),
                        )
                    };
                    self.pending_pattern_reads.push((source, field_type));
                }
                Ok(())
            }
            ResourceInstruction::InitializeOwner { place } => {
                if let Some((source, source_type)) = self.pending_pattern_reads.pop() {
                    let (target_type, mode) = self.local_type(place.local)?;
                    if target_type != &source_type || mode == Some(ParamMode::Read) {
                        return Err(err(
                            &self.source.name,
                            "InitializeOwner del patrón no coincide con payload verificado",
                        ));
                    }
                    if source_type.is_resource() {
                        let movement = c_move_symbol(&source_type).ok_or_else(|| {
                            err(&self.source.name, "payload propietario sin movimiento C")
                        })?;
                        self.output.push_str(&format!(
                            "    {} = {}(&{});\n",
                            local_name(place.local),
                            movement,
                            source
                        ));
                    } else {
                        self.output.push_str(&format!(
                            "    {} = {};\n",
                            local_name(place.local),
                            source
                        ));
                    }
                }
                Ok(())
            }
            ResourceInstruction::BorrowOwner { .. }
            | ResourceInstruction::EndResourceBorrow { .. } => Ok(()),
            ResourceInstruction::AssumeVariant { place, variant } => {
                let ty = self.local_type(place.local)?.0;
                let supported_option =
                    is_supported_option(ty) && matches!(variant.as_str(), "Some" | "None");
                let supported_result =
                    is_supported_result(ty) && matches!(variant.as_str(), "Ok" | "Err");
                let supported_enum = type_mangle(ty).and_then(|name| self.layouts.iter().find(|layout| layout.name == name)).is_some_and(|layout| matches!(&layout.kind, crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } if variants.iter().any(|candidate| candidate.name == *variant)));
                if !supported_option && !supported_result && !supported_enum {
                    return Err(err(
                        &self.source.name,
                        format!("AssumeVariant C no soporta {:?}::{variant}", ty),
                    ));
                }
                Ok(())
            }
            ResourceInstruction::MoveOwner { place } => {
                let (_, mode) = self.local_type(place.local)?;
                if mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        "MoveOwner no puede consumir un parámetro read",
                    ));
                }
                let source = if place.projections.is_empty() {
                    let (ty, _) = self.local_type(place.local)?;
                    if !matches!(
                        ty,
                        Type::String
                            | Type::Resource(_)
                            | Type::Vega {
                                ownership: crate::verified_ir::ValueOwnership::Owned,
                                ..
                            }
                    ) {
                        return Err(err(
                            &self.source.name,
                            "MoveOwner requiere un slot propietario",
                        ));
                    }
                    local_name(place.local)
                } else if let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] =
                    place.projections.as_slice()
                {
                    let root_type = self.local_type(place.local)?.0;
                    if let Some(payload_type) = option_payload_type(root_type) {
                        if variant != "Some" || c_move_symbol(payload_type).is_none() {
                            return Err(err(
                                &self.source.name,
                                "MoveOwner de Option requiere Some con movimiento verificado",
                            ));
                        }
                        let source = format!("{}.value", local_name(place.local));
                        self.output.push_str(&format!("    if (!{}.active || !{}.is_some) lg_panic(\"MoveOwner de Option inválido\");\n    {}.is_some = false;\n", local_name(place.local), local_name(place.local), local_name(place.local)));
                        source
                    } else {
                        let (ok_type, error_type) = result_types(root_type).ok_or_else(|| {
                            err(&self.source.name, "MoveOwner de variante requiere Result C")
                        })?;
                        let payload_type = match variant.as_str() {
                            "Ok" => ok_type,
                            "Err" => error_type,
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    format!("variante MoveOwner C no soportada: {variant}"),
                                ));
                            }
                        };
                        if c_move_symbol(payload_type).is_none() {
                            return Err(err(
                                &self.source.name,
                                format!("payload Result::{variant} no tiene movimiento C"),
                            ));
                        }
                        format!(
                            "{}.as.{}_v",
                            local_name(place.local),
                            if variant == "Ok" { "ok" } else { "err" }
                        )
                    }
                } else {
                    let mut fields = Vec::with_capacity(place.projections.len());
                    for projection in &place.projections {
                        match projection {
                            crate::ownership_cfg::Projection::Field(name) => {
                                fields.push(name.clone())
                            }
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    format!(
                                        "proyección MoveOwner no soportada por C: {:?}",
                                        projection
                                    ),
                                ))
                            }
                        }
                    }
                    let expected = format!(
                        "{}.{}",
                        local_name(place.local),
                        fields
                            .iter()
                            .map(|field| format!("f_{}", ident(field)))
                            .collect::<Vec<_>>()
                            .join(".")
                    );
                    let field_expression = self
                        .resource
                        .values
                        .iter()
                        .find(|expression| {
                            self.local_field_path(expression.id)
                                .is_some_and(|(local, path)| local == place.local && path == fields)
                        })
                        .ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!(
                                    "MoveOwner no encuentra expresión tipada para el campo {}",
                                    expected
                                ),
                            )
                        })?;
                    if c_move_symbol(&field_expression.ty).is_none()
                        || field_expression.access != crate::resource_ir::ResourceAccess::Own
                    {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "campo {} no tiene movimiento propietario C verificado",
                                expected
                            ),
                        ));
                    }
                    expected
                };
                if let Some(remaining) = self.remaining_move_events.get_mut(&place.local) {
                    *remaining = remaining.saturating_sub(1);
                }
                let completed = self.completed_moves.entry(place.local).or_default();
                if *completed > 0 {
                    *completed -= 1;
                } else {
                    self.pending_moves
                        .entry(place.local)
                        .or_default()
                        .push(source);
                }
                Ok(())
            }
            ResourceInstruction::DropOwner { place, ty, .. } => {
                if self.for_struct_bindings.contains_key(&place.local) {
                    return Ok(());
                }
                if let crate::ownership_cfg::OwnershipTerminator::Return(Some(value)) = terminator {
                    if self.value_returns_from_local(*value, place.local) {
                        return Ok(());
                    }
                    if place.projections.is_empty()
                        && self.value_uses_local(*value, place.local, &mut BTreeSet::new())
                    {
                        self.deferred_return_drops.push((place.local, ty.clone()));
                        return Ok(());
                    }
                }
                if !place.projections.is_empty() {
                    let (container_ty, _) = self.local_type(place.local)?;
                    let map_entry_drop_is_owned_by_mutation = place.projections.as_slice()
                        == [crate::ownership_cfg::Projection::DynamicIndex]
                        && map_types(container_ty)
                            .is_some_and(|(key, value)| ty == key || ty == value);
                    if map_entry_drop_is_owned_by_mutation {
                        // MapInsert/MapMutate execute the verified replacement/removal
                        // and retire the dynamic key/value IDs together with their Drop.
                        // Emitting a second projected drop here would double-free the entry.
                        return Ok(());
                    }
                    if place.projections.iter().all(|projection| {
                        matches!(projection, crate::ownership_cfg::Projection::Field(_))
                    }) {
                        let field_path = format!(
                            "{}.{}",
                            local_name(place.local),
                            place
                                .projections
                                .iter()
                                .map(|projection| match projection {
                                    crate::ownership_cfg::Projection::Field(name) => {
                                        format!("f_{}", ident(name))
                                    }
                                    _ => unreachable!(),
                                })
                                .collect::<Vec<_>>()
                                .join(".")
                        );
                        let drop = c_owned_drop(ty).ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!("campo proyectado sin Drop C: {:?} ({:?})", place, ty),
                            )
                        })?;
                        self.output
                            .push_str(&format!("    {}(&{});\n", drop, field_path));
                        return Ok(());
                    }
                    return Err(err(
                        &self.source.name,
                        format!("DropOwner proyectado no tiene lowering C: {:?}", place),
                    ));
                }
                let is_temporary = self
                    .value_slots
                    .values()
                    .any(|temporary| *temporary == place.local);
                if is_temporary {
                    let temporary_value = self.value_slots.iter().find_map(|(value, temporary)| {
                        (*temporary == place.local).then_some(*value)
                    });
                    let consumer = temporary_value.and_then(|temporary| {
                        self.resource
                            .values
                            .iter()
                            .filter(|expression| expression.id.0 > temporary.0)
                            .find(|expression| {
                                matches!(
                                    expression.kind,
                                    crate::resource_ir::ResourceValueOperation::Binary { .. }
                                        | crate::resource_ir::ResourceValueOperation::Index { .. }
                                ) && self.value_uses_local(
                                    expression.id,
                                    place.local,
                                    &mut BTreeSet::new(),
                                )
                            })
                            .map(|expression| expression.id)
                    });
                    if let Some(consumer) = consumer {
                        if !self.emitted.contains(&consumer) {
                            self.deferred_expression_drops.push((
                                consumer,
                                place.local,
                                ty.clone(),
                            ));
                            return Ok(());
                        }
                    }
                }
                let (local_ty, mode) = self.local_type(place.local)?;
                if local_ty != ty || mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        "DropOwner apunta a un slot que no posee el tipo declarado",
                    ));
                }
                if *ty == Type::String {
                    self.output.push_str(&format!(
                        "    lg_owned_str_drop(&{});\n",
                        local_name(place.local)
                    ));
                } else {
                    let drop = c_owned_drop(ty).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo sin destructor C: {:?}", ty),
                        )
                    })?;
                    self.output
                        .push_str(&format!("    {}(&{});\n", drop, local_name(place.local)));
                }
                Ok(())
            }
            ResourceInstruction::AssignLocal { local, value } => {
                let (ty, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) || ty.is_resource() {
                    return Err(err(
                        &self.source.name,
                        "AssignLocal requiere un slot escalar mutable; los propietarios usan AssignOwner",
                    ));
                }
                let value_type = &self.expression(*value)?.ty;
                if value_type != ty {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignLocal cambia el tipo del slot {:?} a {:?}",
                            ty, value_type
                        ),
                    ));
                }
                self.emit_expression(*value)?;
                match ty {
                    Type::Bool | Type::I64 => self.output.push_str(&format!(
                        "    {} = {};
",
                        self.local_access(*local),
                        ssa_name(*value)
                    )),
                    ty if is_option_i64(ty) => self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        ssa_name(*value)
                    )),
                    Type::Unit => {}
                    _ => {
                        return Err(err(
                            &self.source.name,
                            format!("AssignLocal no soportado para {:?}", ty),
                        ))
                    }
                }
                Ok(())
            }
            ResourceInstruction::AssignOwner {
                local,
                value,
                replaces_owner,
            } => {
                let (ty, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignOwner no puede escribir el parámetro read local {} de tipo {:?}",
                            local.0, ty
                        ),
                    ));
                }
                if !ty.is_resource() {
                    if self.expression(*value)?.ty != *ty {
                        return Err(err(
                            &self.source.name,
                            "AssignOwner de valor Copy tiene tipos incompatibles",
                        ));
                    }
                    self.emit_expression(*value)?;
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        ssa_name(*value)
                    ));
                    return Ok(());
                }
                let source = self.owned_expression(*value)?;
                let transfer = format!("transfer_{}", self.next_transfer);
                self.next_transfer += 1;
                if *ty == Type::String {
                    self.output
                        .push_str(&format!("    lg_owned_str {} = {};\n", transfer, source));
                    if *replaces_owner {
                        self.output.push_str(&format!(
                            "    lg_owned_str_drop(&{});\n",
                            local_name(*local)
                        ));
                    }
                    self.output.push_str(&format!(
                        "    {} = lg_owned_str_move(&{});\n",
                        local_name(*local),
                        transfer
                    ));
                } else {
                    let cty = c_owned_type(ty, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            "tipo de AssignOwner sin representación C",
                        )
                    })?;
                    let drop = c_owned_drop(ty).ok_or_else(|| {
                        err(&self.source.name, "tipo de AssignOwner sin destructor C")
                    })?;
                    let move_symbol = c_move_symbol(ty)
                        .ok_or_else(|| err(&self.source.name, "tipo de AssignOwner sin move C"))?;
                    self.output
                        .push_str(&format!("    {} {} = {};\n", cty, transfer, source));
                    if *replaces_owner {
                        self.output
                            .push_str(&format!("    {}(&{});\n", drop, local_name(*local)));
                    }
                    self.output.push_str(&format!(
                        "    {} = {}(&{});\n",
                        local_name(*local),
                        move_symbol,
                        transfer
                    ));
                }
                Ok(())
            }
            ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                self.emit_expression(*call)
            }
            _ => Err(err(
                &self.source.name,
                format!("instrucción Resource SSA sin lowering C: {:?}", instruction),
            )),
        }
    }

    fn value_returns_from_local(&self, value: ValueId, local: crate::verified_ir::LocalId) -> bool {
        let Ok(expression) = self.expression(value) else {
            return false;
        };
        if !expression.ty.is_resource() {
            return false;
        }
        match &expression.kind {
            crate::resource_ir::ResourceValueOperation::Local(source) => *source == local,
            _ => self.value_slots.get(&value).copied() == Some(local),
        }
    }

    fn value_uses_local(
        &self,
        value: ValueId,
        local: crate::verified_ir::LocalId,
        seen: &mut BTreeSet<ValueId>,
    ) -> bool {
        if self.value_slots.get(&value).copied() == Some(local) {
            return true;
        }
        if !seen.insert(value) {
            return false;
        }
        let Ok(expression) = self.expression(value) else {
            return false;
        };
        use crate::resource_ir::ResourceValueOperation as Kind;
        match &expression.kind {
            Kind::Local(found) => *found == local,
            Kind::Unary { operand, .. } | Kind::Try(operand) | Kind::Await(operand) => {
                self.value_uses_local(*operand, local, seen)
            }
            Kind::Binary { left, right, .. }
            | Kind::Index {
                base: left,
                index: right,
            } => {
                self.value_uses_local(*left, local, seen)
                    || self.value_uses_local(*right, local, seen)
            }
            Kind::Call {
                callee, arguments, ..
            } => {
                let receiver_uses = matches!(callee, crate::resource_ir::ResourceCallable::Method { receiver, .. } if self.value_uses_local(*receiver, local, seen));
                receiver_uses
                    || arguments
                        .iter()
                        .any(|argument| self.value_uses_local(*argument, local, seen))
            }
            Kind::Field { base, .. } => self.value_uses_local(*base, local, seen),
            Kind::Lambda { body, .. } => self.value_uses_local(*body, local, seen),
            Kind::List(items) => items
                .iter()
                .any(|item| self.value_uses_local(*item, local, seen)),
            Kind::Map(entries) => entries.iter().any(|(key, value)| {
                self.value_uses_local(*key, local, seen)
                    || self.value_uses_local(*value, local, seen)
            }),
            Kind::Bool(_) | Kind::I64(_) | Kind::F64Bits(_) | Kind::String(_) | Kind::Symbol(_) => {
                false
            }
        }
    }

    fn emit_deferred_return_drops(&mut self) -> Result<()> {
        for (local, ty) in std::mem::take(&mut self.deferred_return_drops) {
            let drop = c_owned_drop(&ty).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("Drop de retorno diferido sin soporte C: {:?}", ty),
                )
            })?;
            self.output
                .push_str(&format!("    {}(&{});\n", drop, local_name(local)));
        }
        Ok(())
    }

    fn emit_deferred_expression_drops(&mut self, value: ValueId) -> Result<()> {
        let mut pending = Vec::new();
        for (consumer, local, ty) in std::mem::take(&mut self.deferred_expression_drops) {
            if consumer == value {
                let drop = c_owned_drop(&ty).ok_or_else(|| {
                    err(
                        &self.source.name,
                        format!("Drop de temporal diferido sin soporte C: {:?}", ty),
                    )
                })?;
                self.output
                    .push_str(&format!("    {}(&{});\n", drop, local_name(local)));
            } else {
                pending.push((consumer, local, ty));
            }
        }
        self.deferred_expression_drops = pending;
        Ok(())
    }

    fn emit_terminator(
        &mut self,
        block_id: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        match terminator {
            Term::Jump(target) => {
                if let Some(headers) = self.for_exits.get(target) {
                    for header in headers {
                        self.output.push_str(&format!(
                            "    for_started_{} = false;\n    for_index_{} = 0;\n",
                            header, header
                        ));
                    }
                }
                self.output
                    .push_str(&format!("    goto vega_block_{};\n", target));
            }
            Term::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.emit_expression(*condition)?;
                self.output.push_str(&format!(
                    "    if (ssa_{}) goto vega_block_{}; else goto vega_block_{};\n",
                    condition.0, then_block, else_block
                ));
            }
            Term::Match {
                scrutinee,
                arms,
                otherwise,
            } => {
                let scrutinee_type = self.expression(*scrutinee)?.ty.clone();
                if let Some((ok_type, error_type)) = result_types(&scrutinee_type) {
                    self.emit_expression(*scrutinee)?;
                    let expression = self.expression(*scrutinee)?;
                    let source = if let crate::resource_ir::ResourceValueOperation::Local(local) =
                        &expression.kind
                    {
                        if expression.access == crate::resource_ir::ResourceAccess::Own {
                            ssa_name(*scrutinee)
                        } else {
                            self.local_access(*local)
                        }
                    } else {
                        self.value_slots
                            .get(scrutinee)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(*scrutinee))
                    };
                    let mut seen_ok = false;
                    let mut seen_err = false;
                    let mut seen_wildcard = false;
                    for (pattern, target) in arms {
                        match pattern {
                            crate::verified_ir::FrontendPattern::Variant { name, args }
                                if (name == "Ok" || name == "Err") && args.len() == 1 =>
                            {
                                let (seen, payload) = if name == "Ok" {
                                    (&mut seen_ok, ok_type)
                                } else {
                                    (&mut seen_err, error_type)
                                };
                                if *seen {
                                    return Err(err(
                                        &self.source.name,
                                        format!("variante Result::{} duplicada en Match", name),
                                    ));
                                }
                                *seen = true;
                                match &args[0] {
                                    crate::verified_ir::FrontendPattern::Bind(local) => {
                                        if self.local_type(*local)?.0 != payload {
                                            return Err(err(
                                                &self.source.name,
                                                format!(
                                                    "binding de Result::{} tiene tipo incompatible",
                                                    name
                                                ),
                                            ));
                                        }
                                    }
                                    crate::verified_ir::FrontendPattern::Wildcard => {}
                                    _ => {
                                        return Err(err(
                                            &self.source.name,
                                            format!("patrón Result::{} no soportado", name),
                                        ));
                                    }
                                }
                                let condition = if name == "Ok" {
                                    format!("{}.ok", source)
                                } else {
                                    format!("(!{}.ok)", source)
                                };
                                self.output.push_str(&format!(
                                    "    if ({}) goto vega_block_{};\n",
                                    condition, target
                                ));
                            }
                            crate::verified_ir::FrontendPattern::Wildcard if !seen_wildcard => {
                                seen_wildcard = true;
                                self.output
                                    .push_str(&format!("    goto vega_block_{};\n", target));
                            }
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "patrones Match duplicados o no soportados para Result",
                                ));
                            }
                        }
                    }
                    self.output
                        .push_str(&format!("    goto vega_block_{};\n", otherwise));
                } else if is_option_i64(&scrutinee_type) {
                    self.emit_expression(*scrutinee)?;
                    let mut seen_some = false;
                    let mut seen_none = false;
                    let mut seen_wildcard = false;
                    for (pattern, target) in arms {
                        match pattern {
                            crate::verified_ir::FrontendPattern::Variant { name, args }
                                if name == "Some" && args.len() == 1 && !seen_some =>
                            {
                                seen_some = true;
                                match &args[0] {
                                    crate::verified_ir::FrontendPattern::Bind(local) => {
                                        if self.local_type(*local)?.0 != &Type::I64 {
                                            return Err(err(
                                                &self.source.name,
                                                "Some(value) de Option[Int] requiere binding Int",
                                            ));
                                        }
                                        self.output.push_str(&format!(
                                            "    if (ssa_{}.is_some) {{ {} = ssa_{}.value; goto vega_block_{}; }}\n",
                                            scrutinee.0,
                                            local_name(*local),
                                            scrutinee.0,
                                            target
                                        ));
                                    }
                                    crate::verified_ir::FrontendPattern::Wildcard => {
                                        self.output.push_str(&format!(
                                            "    if (ssa_{}.is_some) goto vega_block_{};\n",
                                            scrutinee.0, target
                                        ));
                                    }
                                    _ => {
                                        return Err(err(
                                            &self.source.name,
                                            "patrón Some no soportado para Option[Int]",
                                        ));
                                    }
                                }
                            }
                            crate::verified_ir::FrontendPattern::Variant { name, args }
                                if name == "None" && args.is_empty() && !seen_none =>
                            {
                                seen_none = true;
                                self.output.push_str(&format!(
                                    "    if (!ssa_{}.is_some) goto vega_block_{};\n",
                                    scrutinee.0, target
                                ));
                            }
                            crate::verified_ir::FrontendPattern::Wildcard if !seen_wildcard => {
                                seen_wildcard = true;
                                self.output
                                    .push_str(&format!("    goto vega_block_{};\n", target));
                            }
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "patrones Match duplicados o no soportados para Option[Int]",
                                ));
                            }
                        }
                    }
                    self.output
                        .push_str(&format!("    goto vega_block_{};\n", otherwise));
                } else if let Some(payload_type) = option_payload_type(&scrutinee_type)
                    .filter(|_| is_supported_option(&scrutinee_type))
                    .cloned()
                {
                    self.emit_expression(*scrutinee)?;
                    let expression = self.expression(*scrutinee)?;
                    let source = if let crate::resource_ir::ResourceValueOperation::Local(local) =
                        &expression.kind
                    {
                        if expression.access == crate::resource_ir::ResourceAccess::Own {
                            ssa_name(*scrutinee)
                        } else {
                            self.local_access(*local)
                        }
                    } else {
                        self.value_slots
                            .get(scrutinee)
                            .copied()
                            .map(local_name)
                            .unwrap_or_else(|| ssa_name(*scrutinee))
                    };
                    let mut seen_some = false;
                    let mut seen_none = false;
                    let mut seen_wildcard = false;
                    for (pattern, target) in arms {
                        match pattern {
                            crate::verified_ir::FrontendPattern::Variant { name, args }
                                if name == "Some" && args.len() == 1 && !seen_some =>
                            {
                                seen_some = true;
                                match &args[0] {
                                    crate::verified_ir::FrontendPattern::Bind(local)
                                        if self.local_type(*local)?.0 == &payload_type => {}
                                    crate::verified_ir::FrontendPattern::Wildcard => {}
                                    _ => {
                                        return Err(err(
                                            &self.source.name,
                                            "binding Some incompatible con Option payload",
                                        ))
                                    }
                                }
                                self.output.push_str(&format!(
                                    "    if ({}.is_some) goto vega_block_{};\n",
                                    source, target
                                ));
                            }
                            crate::verified_ir::FrontendPattern::Variant { name, args }
                                if name == "None" && args.is_empty() && !seen_none =>
                            {
                                seen_none = true;
                                self.output.push_str(&format!(
                                    "    if (!{}.is_some) goto vega_block_{};\n",
                                    source, target
                                ));
                            }
                            crate::verified_ir::FrontendPattern::Wildcard if !seen_wildcard => {
                                seen_wildcard = true;
                                self.output
                                    .push_str(&format!("    goto vega_block_{};\n", target));
                            }
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "patrones Option duplicados o no soportados",
                                ))
                            }
                        }
                    }
                    self.output
                        .push_str(&format!("    goto vega_block_{};\n", otherwise));
                } else if let Some(enum_layout) = self.layouts.iter().find(|layout| {
                    Some(layout.name.as_str()) == type_mangle(&scrutinee_type).as_deref()
                        && matches!(
                            layout.kind,
                            crate::verified_ir::FrontendTypeLayoutKind::Enum { .. }
                        )
                }) {
                    self.emit_expression(*scrutinee)?;
                    let expression = self.expression(*scrutinee)?;
                    let enum_source =
                        if let crate::resource_ir::ResourceValueOperation::Local(local) =
                            &expression.kind
                        {
                            if expression.access == crate::resource_ir::ResourceAccess::Own {
                                ssa_name(*scrutinee)
                            } else {
                                self.local_access(*local)
                            }
                        } else {
                            self.value_slots
                                .get(scrutinee)
                                .copied()
                                .map(local_name)
                                .unwrap_or_else(|| ssa_name(*scrutinee))
                        };
                    let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } =
                        &enum_layout.kind
                    else {
                        unreachable!()
                    };
                    let mut seen = BTreeSet::new();
                    let mut wildcard = false;
                    for (pattern, target) in arms {
                        match pattern {
                            crate::verified_ir::FrontendPattern::Variant { name, args } => {
                                let Some(variant) =
                                    variants.iter().find(|variant| variant.name == *name)
                                else {
                                    return Err(err(
                                        &self.source.name,
                                        format!("variante enum desconocida {name}"),
                                    ));
                                };
                                if !seen.insert(name) || args.len() != variant.fields.len() {
                                    return Err(err(
                                        &self.source.name,
                                        "patrón enum duplicado o aridad incompatible",
                                    ));
                                }
                                self.output.push_str(&format!(
                                    "    if ({}.tag == lg_{}_T_{}) goto vega_block_{};\n",
                                    enum_source,
                                    enum_layout.name,
                                    ident(name),
                                    target
                                ));
                            }
                            crate::verified_ir::FrontendPattern::Wildcard if !wildcard => {
                                wildcard = true;
                                self.output
                                    .push_str(&format!("    goto vega_block_{};\n", target));
                            }
                            _ => return Err(err(&self.source.name, "patrón enum no soportado")),
                        }
                    }
                    self.output
                        .push_str(&format!("    goto vega_block_{};\n", otherwise));
                } else {
                    return Err(err(
                        &self.source.name,
                        "Match C requiere Option[Int], Result o enum con layout verificado",
                    ));
                }
            }
            Term::ForNext {
                iterable,
                pattern,
                body,
                exit,
                ..
            } => {
                let list_type = self.expression(*iterable)?.ty.clone();
                let element_type = list_element_type(&list_type).cloned();
                let struct_elements = element_type.as_ref().is_some_and(is_nominal_owned_type);
                let string_elements = is_list_string(&list_type);
                if !is_list_i64(&list_type) && !struct_elements && !string_elements {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "ForNext C no tiene iterador verificado para {:?}",
                            list_type
                        ),
                    ));
                }
                let binding = match pattern {
                    crate::verified_ir::FrontendPattern::Bind(local) => {
                        if Some(self.local_type(*local)?.0) != element_type.as_ref() {
                            return Err(err(
                                &self.source.name,
                                "binding de ForNext no coincide con el tipo del elemento",
                            ));
                        }
                        Some(*local)
                    }
                    crate::verified_ir::FrontendPattern::Wildcard => None,
                    _ => {
                        return Err(err(
                            &self.source.name,
                            "patrón de iteración no soportado para List[Int]",
                        ));
                    }
                };
                let view = if string_elements {
                    self.list_string_view_expression(*iterable)?
                } else {
                    self.list_view_expression(*iterable)?
                };
                self.output.push_str(&format!(
                    "    if (!for_started_{}) {{ for_index_{} = 0; for_started_{} = true; }}\n",
                    block_id, block_id, block_id
                ));
                self.output.push_str(&format!(
                    "    if (for_index_{} < {}.len) {{\n",
                    block_id, view
                ));
                if let Some(local) = binding {
                    if struct_elements {
                        self.output.push_str(&format!(
                            "        for_item_{} = &{}.ptr[for_index_{}];\n",
                            block_id, view, block_id
                        ));
                    } else if string_elements {
                        self.output.push_str(&format!(
                            "        {} = lg_owned_str_clone_dynamic(&{}.ptr[for_index_{}]);\n",
                            local_name(local),
                            view,
                            block_id
                        ));
                    } else {
                        self.output.push_str(&format!(
                            "        {} = lg_list_i64_at({}, for_index_{});\n",
                            local_name(local),
                            view,
                            block_id
                        ));
                    }
                }
                self.output.push_str(&format!(
                    "        ++for_index_{};\n        goto vega_block_{};\n    }} else {{\n        for_started_{} = false;\n        for_index_{} = 0;\n        goto vega_block_{};\n    }}\n",
                    block_id, body, block_id, block_id, exit
                ));
            }
            Term::Try {
                operand,
                result: try_value,
                success,
                error,
                error_conversion,
            } => {
                let operand_type = self.expression(*operand)?.ty.clone();
                if let Some(payload) =
                    option_payload_type(&operand_type).filter(|payload| **payload == Type::I64)
                {
                    if option_payload_type(&self.resource.owner_model.return_type) != Some(payload)
                    {
                        return Err(err(
                            &self.source.name,
                            "? de Option[Int] requiere retorno Option[Int]",
                        ));
                    }
                    self.emit_expression(*operand)?;
                    let source = match &self.expression(*operand)?.kind {
                        crate::resource_ir::ResourceValueOperation::Local(local)
                            if self.expression(*operand)?.access
                                != crate::resource_ir::ResourceAccess::Own =>
                        {
                            local_name(*local)
                        }
                        _ => ssa_name(*operand),
                    };
                    self.output.push_str(&format!(
                        "    if (!{}.is_some) goto vega_block_{};\n",
                        source, error
                    ));
                    let destination = self
                        .value_slots
                        .get(try_value)
                        .copied()
                        .map(local_name)
                        .unwrap_or_else(|| ssa_name(*try_value));
                    self.output.push_str(&format!(
                        "    {} = {}.value;\n    goto vega_block_{};\n",
                        destination, source, success
                    ));
                    self.emitted.insert(*try_value);
                    return Ok(());
                }
                let (ok_type, error_type) = result_types(&operand_type).ok_or_else(|| {
                    err(
                        &self.source.name,
                        "el operador ? requiere Result soportado en C",
                    )
                })?;
                let (_, return_error) = result_types(&self.resource.owner_model.return_type)
                    .ok_or_else(|| {
                        err(
                            &self.source.name,
                            "la función debe retornar Result para usar ?",
                        )
                    })?;
                let conversion = error_conversion.as_ref().filter(|conversion| {
                    conversion.source == *error_type && conversion.destination == *return_error
                });
                if error_type != return_error && conversion.is_none() {
                    return Err(err(
                        &self.source.name,
                        "la propagación Result requiere un From resuelto y verificado",
                    ));
                }
                let result_drop = c_owned_drop(&operand_type)
                    .ok_or_else(|| err(&self.source.name, "Result sin Drop C"))?;
                let moved = self.owned_expression(*operand)?;
                let temporary = format!("try_result_{}", block_id);
                self.output.push_str(&format!(
                    "    {} = {};\n    if (!{}.ok) goto vega_block_{};\n",
                    temporary, moved, temporary, error
                ));
                let destination = self
                    .value_slots
                    .get(try_value)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*try_value));
                if ok_type.is_resource() {
                    let move_symbol = c_move_symbol(ok_type)
                        .ok_or_else(|| err(&self.source.name, "payload Ok sin move C"))?;
                    self.output.push_str(&format!(
                        "    {} = {}(&{}.as.ok_v);\n",
                        destination, move_symbol, temporary
                    ));
                } else {
                    self.output
                        .push_str(&format!("    {} = {}.as.ok_v;\n", destination, temporary));
                }
                self.output.push_str(&format!(
                    "    {}(&{});\n    goto vega_block_{};\n",
                    result_drop, temporary, success
                ));
                self.emitted.insert(*try_value);
            }
            Term::Propagate {
                operand,
                result,
                error_conversion,
            } => {
                let operand_type = self.expression(*operand)?.ty.clone();
                if option_payload_type(&operand_type) == Some(&Type::I64)
                    && option_payload_type(&self.resource.owner_model.return_type)
                        == Some(&Type::I64)
                {
                    self.output
                        .push_str("    return (lg_option_i64){ .is_some = false, .value = 0 };\n");
                    return Ok(());
                }
                let (_, error_type) = result_types(&operand_type).ok_or_else(|| {
                    err(
                        &self.source.name,
                        "propagación requiere Result soportado en C",
                    )
                })?;
                let (_, return_error) = result_types(&self.resource.owner_model.return_type)
                    .ok_or_else(|| {
                        err(
                            &self.source.name,
                            "la función que propaga debe retornar Result",
                        )
                    })?;
                let result_drop = c_owned_drop(&operand_type)
                    .ok_or_else(|| err(&self.source.name, "Result sin Drop C"))?;
                let conversion = error_conversion.as_ref().filter(|conversion| {
                    conversion.source == *error_type && conversion.destination == *return_error
                });
                if error_type != return_error && conversion.is_none() {
                    return Err(err(
                        &self.source.name,
                        "la propagación Result requiere un From verificado para estos tipos de error",
                    ));
                }
                let error_c_type = c_owned_type(return_error, None)
                    .ok_or_else(|| err(&self.source.name, "payload Err sin representación C"))?;
                let error_move = c_move_symbol(error_type);
                let predecessors = self
                    .resource
                    .blocks
                    .iter()
                    .filter(|block| {
                        matches!(
                            &block.terminator,
                            Term::Try {
                                operand: source,
                                result: try_value,
                                ..
                            } if source == operand && try_value == result
                        )
                    })
                    .collect::<Vec<_>>();
                if predecessors.len() != 1 {
                    return Err(err(
                        &self.source.name,
                        "Propagate requiere exactamente un Try productor del mismo ValueId",
                    ));
                }
                let temporary = format!("try_result_{}", predecessors[0].id);
                let result_name = type_mangle(&self.resource.owner_model.return_type)
                    .ok_or_else(|| err(&self.source.name, "retorno Result sin nombre C"))?;
                self.output.push_str(&format!(
                    "    if ({}.ok) lg_panic(\"propagación desde Result::Ok\");\n",
                    temporary
                ));
                let source_error_value = if error_type.is_resource() {
                    let move_symbol = error_move
                        .ok_or_else(|| err(&self.source.name, "payload Err sin move C"))?;
                    if conversion
                        .as_ref()
                        .is_some_and(|conversion| conversion.parameter_mode == ParamMode::Read)
                    {
                        format!("{}.as.err_v", temporary)
                    } else {
                        format!("{}(&{}.as.err_v)", move_symbol, temporary)
                    }
                } else {
                    format!("{}.as.err_v", temporary)
                };
                let error_value = if let Some(conversion) = conversion {
                    let symbol = self
                        .symbols
                        .get(&conversion.function)
                        .ok_or_else(|| err(&self.source.name, "From verificado sin símbolo C"))?;
                    let argument = match conversion.parameter_mode {
                        ParamMode::Own => source_error_value.clone(),
                        ParamMode::Read if is_nominal_owned_type(error_type) => {
                            format!("&{}.as.err_v", temporary)
                        }
                        ParamMode::Read if *error_type == Type::String => {
                            format!("lg_owned_str_borrow(&{}.as.err_v)", temporary)
                        }
                        ParamMode::Read => source_error_value.clone(),
                        ParamMode::Mut => {
                            return Err(err(
                                &self.source.name,
                                "From no puede requerir un error mut prestado",
                            ))
                        }
                    };
                    format!("{}({})", symbol, argument)
                } else {
                    source_error_value
                };
                let propagated = format!("propagated_error_{}", block_id);
                if self.source.name == "main"
                    && result_types(&self.resource.owner_model.return_type)
                        .is_some_and(|(ok, error)| *ok == Type::Unit && is_error_type(error))
                {
                    self.output.push_str(&format!(
                        "    {} {} = {};\n    {}(&{});\n    lg_print_str({}.msg);\n    lg_drop_Error(&{});\n    return 1;\n",
                        error_c_type,
                        propagated,
                        error_value,
                        result_drop,
                        temporary,
                        propagated,
                        propagated
                    ));
                } else {
                    self.output.push_str(&format!(
                        "    {} {} = {};\n    {}(&{});\n    return (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                        error_c_type,
                        propagated,
                        error_value,
                        result_drop,
                        temporary,
                        result_name,
                        propagated
                    ));
                }
            }
            Term::Return(Some(value))
                if self.source.name == "main"
                    && result_types(&self.resource.owner_model.return_type)
                        .is_some_and(|(ok, error)| *ok == Type::Unit && is_error_type(error)) =>
            {
                let result_name = type_mangle(&self.resource.owner_model.return_type)
                    .ok_or_else(|| err(&self.source.name, "main Result sin tipo C"))?;
                let returned = self.owned_expression(*value)?;
                self.emit_deferred_return_drops()?;
                let result = format!("main_result_{}", block_id);
                self.output.push_str(&format!(
                    "    lg_{} {} = {};\n    if (!{}.ok) {{ lg_print_str({}.as.err_v.msg); lg_drop_{}(&{}); return 1; }}\n    lg_drop_{}(&{});\n    return 0;\n",
                    result_name,
                    result,
                    returned,
                    result,
                    result,
                    result_name,
                    result,
                    result_name,
                    result
                ));
            }
            Term::Return(Some(value)) if self.resource.owner_model.return_type.is_resource() => {
                let returned = self.owned_expression(*value)?;
                self.emit_deferred_return_drops()?;
                self.output.push_str(&format!("    return {};\n", returned));
            }
            Term::Return(Some(value)) if self.resource.owner_model.return_type == Type::Unit => {
                self.emit_expression(*value)?;
                self.emit_deferred_return_drops()?;
                self.output.push_str("    return 0;\n");
            }
            Term::Return(Some(value)) => {
                self.emit_expression(*value)?;
                self.emit_deferred_return_drops()?;
                self.output
                    .push_str(&format!("    return ssa_{};\n", value.0));
            }
            Term::Return(None) if self.resource.owner_model.return_type == Type::Unit => {
                self.output.push_str("    return 0;\n");
            }
            Term::Return(None) => {
                return Err(err(
                    &self.source.name,
                    "retorno vacío en función con tipo de retorno no Unit",
                ));
            }
            Term::Unreachable => self.output.push_str("    __builtin_unreachable();\n"),
        }
        Ok(())
    }

    fn emit(mut self) -> Result<String> {
        let mut parameter_locals = BTreeSet::new();
        for parameter in &self.resource.params {
            parameter_locals.insert(parameter.local);
        }
        let return_type =
            c_owned_type(&self.resource.owner_model.return_type, None).ok_or_else(|| {
                err(
                    &self.source.name,
                    "tipo de retorno fuera del subconjunto Resource SSA C",
                )
            })?;
        let c_return = if self.source.name == "main" {
            "int".to_string()
        } else {
            return_type
        };
        let mut parameters = Vec::new();
        for parameter in &self.resource.params {
            let (ty, _mode) = self.local_type(parameter.local)?;
            let cty = c_owned_type(ty, Some(parameter.mode)).ok_or_else(|| {
                err(
                    &self.source.name,
                    "tipo de parámetro fuera del subconjunto Resource SSA C",
                )
            })?;
            if parameter.mode == ParamMode::Mut
                && (matches!(ty, Type::Bool | Type::I64) || is_nominal_owned_type(ty))
            {
                parameters.push(format!("{} *{}", cty, local_name(parameter.local)));
            } else if parameter.mode == ParamMode::Mut {
                return Err(err(
                    &self.source.name,
                    "parámetro mut String/scalar no soportado por Resource SSA C",
                ));
            } else {
                parameters.push(format!("{} {}", cty, local_name(parameter.local)));
            }
        }
        if self.source.name == "main" && !parameters.is_empty() {
            return Err(err(&self.source.name, "main no puede recibir parámetros"));
        }
        let symbol = if self.source.name == "main" {
            "main".into()
        } else {
            format!("vega_{}", ident(&self.source.name))
        };
        self.output.push_str(&format!(
            "{} {}({}) {{\n",
            c_return,
            symbol,
            if parameters.is_empty() {
                "void".into()
            } else {
                parameters.join(", ")
            }
        ));
        for (local, ty, mode) in &self.resource.locals {
            if parameter_locals.contains(local) || self.for_struct_bindings.contains_key(local) {
                continue;
            }
            let cty = c_owned_type(ty, *mode).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("local {} no soportado: {:?}", local.0, ty),
                )
            })?;
            let initializer = match ty {
                Type::String => "{0}",
                Type::Bool => "false",
                Type::I64 => "0",
                Type::Unit => "0",
                _ => "{0}",
            };
            self.output.push_str(&format!(
                "    {} {} = {};\n",
                cty,
                local_name(*local),
                initializer
            ));
        }
        let mut declared_locals = parameter_locals;
        declared_locals.extend(self.resource.locals.iter().map(|(local, _, _)| *local));
        for (value, local) in &self.resource.owner_model.temporary_values {
            if declared_locals.contains(local) {
                continue;
            }
            let ty = &self.expression(*value)?.ty;
            let cty = c_owned_type(ty, None).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("temporal de ValueId {} sin tipo C: {:?}", value.0, ty),
                )
            })?;
            self.output
                .push_str(&format!("    {} {} = {{0}};\n", cty, local_name(*local)));
            declared_locals.insert(*local);
        }
        for (local, block) in &self.for_struct_bindings {
            let ty = self.local_type(*local)?.0;
            let cty = c_owned_type(ty, None)
                .ok_or_else(|| err(&self.source.name, "elemento struct de ForNext sin tipo C"))?;
            self.output
                .push_str(&format!("    const {} *for_item_{} = NULL;\n", cty, block));
        }
        for expression in &self.resource.values {
            match &expression.ty {
                Type::String => {
                    let needs_owned_temp = match &expression.kind {
                        crate::resource_ir::ResourceValueOperation::Local(_) => {
                            self.owned_values.contains(&expression.id)
                        }
                        _ => !self.value_slots.contains_key(&expression.id),
                    };
                    if needs_owned_temp {
                        self.output.push_str(&format!(
                            "    lg_owned_str {} = {{0}};\n",
                            ssa_name(expression.id)
                        ));
                    }
                }
                Type::Bool => self
                    .output
                    .push_str(&format!("    bool {} = false;\n", ssa_name(expression.id))),
                Type::I64 => self
                    .output
                    .push_str(&format!("    int64_t {} = 0;\n", ssa_name(expression.id))),
                other if is_option_i64(other) => self.output.push_str(&format!(
                    "    lg_option_i64 {} = {{0}};\n",
                    ssa_name(expression.id)
                )),
                other if is_supported_option(other) => {
                    let cty = c_owned_type(other, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("Option SSA sin C type: {:?}", other),
                        )
                    })?;
                    self.output.push_str(&format!(
                        "    {} {} = {{0}};\n",
                        cty,
                        ssa_name(expression.id)
                    ));
                }
                Type::Unit => self.output.push_str(&format!(
                    "    lg_unit {} = (lg_unit)0; (void){};\n",
                    ssa_name(expression.id),
                    ssa_name(expression.id)
                )),
                other if other.is_resource() => {
                    let cty = c_owned_type(other, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo SSA propietario sin C type: {:?}", other),
                        )
                    })?;
                    self.output.push_str(&format!(
                        "    {} {} = {{0}};\n",
                        cty,
                        ssa_name(expression.id)
                    ));
                }
                other => {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "ValueId {} con tipo fuera del subconjunto Resource SSA C: {:?}",
                            expression.id.0, other
                        ),
                    ))
                }
            }
            if expression.ty == Type::String
                && matches!(
                    &expression.kind,
                    crate::resource_ir::ResourceValueOperation::Binary {
                        op: FrontendBinaryOp::Add,
                        ..
                    }
                )
            {
                self.output
                    .push_str(&format!("    lg_str joined_{} = {{0}};\n", expression.id.0));
            }
        }
        for block in &self.resource.blocks {
            if let crate::ownership_cfg::OwnershipTerminator::Try { operand, .. } =
                &block.terminator
            {
                let ty = &self.expression(*operand)?.ty;
                if result_types(ty).is_some() {
                    let cty = c_owned_type(ty, None)
                        .ok_or_else(|| err(&self.source.name, "Try sin tipo C"))?;
                    self.output
                        .push_str(&format!("    {} try_result_{} = {{0}};\n", cty, block.id));
                }
            }
            if matches!(
                &block.terminator,
                crate::ownership_cfg::OwnershipTerminator::ForNext { .. }
            ) {
                self.output.push_str(&format!(
                    "    bool for_started_{} = false;\n    int64_t for_index_{} = 0;\n",
                    block.id, block.id
                ));
            }
        }
        self.output
            .push_str(&format!("    goto vega_block_{};\n", self.resource.entry));
        for block in &self.resource.blocks {
            self.output
                .push_str(&format!("vega_block_{}: ;\n", block.id));
            self.deferred_return_drops.clear();
            for instruction in &block.instructions {
                self.emit_instruction(instruction, &block.terminator)?;
                if let ResourceInstruction::AllocateString { value, .. } = instruction {
                    self.emit_deferred_expression_drops(*value)?;
                }
            }
            self.emit_terminator(block.id, &block.terminator)?;
        }
        for (local, _, _) in &self.resource.locals {
            if !self.for_struct_bindings.contains_key(local) {
                self.output
                    .push_str(&format!("    (void){};\n", local_name(*local)));
            }
        }
        for expression in &self.resource.values {
            let has_ssa_storage = match (&expression.ty, &expression.kind) {
                (Type::String, crate::resource_ir::ResourceValueOperation::Local(_)) => {
                    self.owned_values.contains(&expression.id)
                }
                (Type::String, _) => !self.value_slots.contains_key(&expression.id),
                _ => true,
            };
            if has_ssa_storage {
                self.output
                    .push_str(&format!("    (void){};\n", ssa_name(expression.id)));
            }
        }
        if self.pending_moves.values().any(|moves| !moves.is_empty())
            || self.completed_moves.values().any(|count| *count != 0)
            || self.remaining_move_events.values().any(|count| *count != 0)
        {
            return Err(err(&self.source.name, format!(
                "MoveOwner sin correspondencia de consumo en Resource SSA C: pending={:?}, completed={:?}, remaining={:?}",
                self.pending_moves, self.completed_moves, self.remaining_move_events
            )));
        }
        self.output.push_str("}\n\n");
        Ok(self.output)
    }
}

fn is_external_record_type(ty: &Type) -> bool {
    matches!(ty, Type::Vega { head, ownership: crate::verified_ir::ValueOwnership::Owned, .. } if head.contains('.'))
}

fn is_external_layout_name(name: &str) -> bool {
    name.contains('.') || name.starts_with("store_")
}

#[cfg(test)]
pub fn generate(frontend: &FrontendModule, resources: &ResourceSsaModule) -> Result<String> {
    // Keep the public emitter fail-closed as well: callers must not be able to
    // bypass the capability check and obtain partially emitted C. This is an
    // AST-free backend; unsupported declarations/instructions are never
    // reconstructed from the source tree.
    if let Some(reason) = support_error(resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    // `verify(resources)` checks the IR's internal consistency, but it does not
    // prove that this exact instance came from the frontend supplied here.
    // Keep the public emitter fail-closed even when called outside
    // `codegen::generate_verified_with_resources`.
    let canonical = crate::resource_ir::lower_and_verify(frontend).map_err(|errors| {
        err(
            "<Resource SSA>",
            errors
                .into_iter()
                .map(|error| format!("{}: {}", error.function, error.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    if &canonical != resources {
        return Err(err(
            "<Resource SSA>",
            "Resource SSA no corresponde exactamente al frontend suministrado",
        ));
    }
    let low_level = crate::resource_ir::lower_to_low_level(resources);
    generate_verified(&low_level)
}

/// Emit from the Resource SSA instance already bound to a private
/// `VerifiedBackendModule`. This entry point checks the IR's own invariants
/// without lowering the frontend a second time to recreate OwnerIds.
#[cfg(test)]
pub(crate) fn generate_verified(
    low_level: &crate::verified_ir::ResourceLowLevelModule,
) -> Result<String> {
    let resources = crate::resource_ir::from_low_level(low_level)
        .map_err(|message| err("<Resource low-level C>", message))?;
    if let Some(reason) = support_error(&resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    crate::resource_ir::verify(&resources).map_err(|errors| {
        err(
            "<Resource SSA>",
            errors
                .into_iter()
                .map(|e| format!("{}: {}", e.function, e.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    emit_resources(&resources)
}

/// Emit from the private low-level instance held by `VerifiedBackendModule`.
/// Its constructor already verified the Resource/low-level binding, so this
/// path intentionally does not consult the embedded provenance frontend again.
pub(crate) fn generate_bound(
    low_level: &crate::verified_ir::ResourceLowLevelModule,
) -> Result<String> {
    let resources = crate::resource_ir::from_low_level(low_level)
        .map_err(|message| err("<Resource low-level C>", message))?;
    if let Some(reason) = support_error(&resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    emit_resources(&resources)
}

fn emit_resources(resources: &ResourceSsaModule) -> Result<String> {
    if let Some(reason) = support_error(resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    let functions = resources
        .functions
        .iter()
        .map(|function| (function.name.clone(), function))
        .collect::<HashMap<_, _>>();
    let mut symbols = HashMap::new();
    let mut used = BTreeSet::new();
    for function in &resources.functions {
        let symbol = if function.name == "main" {
            "main".into()
        } else {
            format!("vega_{}", ident(&function.name))
        };
        if !used.insert(symbol.clone()) {
            return Err(err(
                &function.name,
                format!("colisión de símbolo C {}", symbol),
            ));
        }
        symbols.insert(function.name.clone(), symbol);
    }

    let concrete_layouts = specialized_layouts(&resources.metadata, &resources.functions)?;
    let mut output = emit_opaque_layouts(&concrete_layouts)?;
    output.push_str(&emit_net_runtime_helpers(resources));
    output.push_str(&emit_map_helpers(resources));
    output.push_str(&emit_layout_drop_glue(&concrete_layouts)?);
    output.push_str(&emit_result_helpers(resources)?);
    output.push_str(&emit_external_prototypes(resources)?);
    for resource in &resources.functions {
        let return_type = c_owned_type(&resource.return_type, None).ok_or_else(|| {
            err(
                &resource.name,
                "tipo de retorno no soportado por Resource SSA C",
            )
        })?;
        let c_return = if resource.name == "main" {
            "int".to_string()
        } else {
            return_type
        };
        let mut params = Vec::new();
        for parameter in &resource.params {
            let local = resource
                .locals
                .get(parameter.local.0 as usize)
                .ok_or_else(|| err(&resource.name, "parámetro con LocalId inexistente"))?;
            let ty = c_owned_type(&local.1, Some(parameter.mode)).ok_or_else(|| {
                err(
                    &resource.name,
                    "tipo de parámetro no soportado por Resource SSA C",
                )
            })?;
            if parameter.mode == ParamMode::Mut
                && (matches!(&local.1, Type::Bool | Type::I64) || is_nominal_owned_type(&local.1))
            {
                params.push(format!("{} *{}", ty, local_name(parameter.local)));
            } else {
                params.push(format!("{} {}", ty, local_name(parameter.local)));
            }
        }
        output.push_str(&format!(
            "{} {}({});\n",
            c_return,
            symbols[&resource.name],
            if params.is_empty() {
                "void".into()
            } else {
                params.join(", ")
            }
        ));
    }
    output.push('\n');
    for resource in &resources.functions {
        output.push_str(
            &FunctionEmitter::new(
                resource,
                resource,
                &functions,
                &symbols,
                &resources.metadata.external_calls,
                &resources.metadata.external_generics,
                &concrete_layouts,
            )
            .emit()?,
        );
    }
    Ok(output)
}

/// Selects the AST-free emitter only when every declaration, expression,
/// terminator and Resource SSA instruction belongs to the implemented subset.
/// This is a capability predicate, not permission to fall back to AST codegen.
fn resource_value_by_id(
    function: &ResourceSsaFunction,
    id: ValueId,
) -> Option<&crate::resource_ir::ResourceValue> {
    function.values.iter().find(|value| value.id == id)
}

fn specialized_resource_layouts(
    metadata: &crate::resource_ir::ResourceModuleMetadata,
    functions: &[ResourceSsaFunction],
) -> Result<Vec<crate::resource_ir::ResourceTypeLayout>> {
    use crate::resource_ir::{ResourceTypeLayout, ResourceTypeLayoutKind as Kind};
    use crate::verified_ir::LayoutField;
    let generic_layouts = metadata
        .layouts
        .iter()
        .filter(|layout| !layout.generic_params.is_empty())
        .map(|layout| (layout.name.clone(), layout))
        .collect::<HashMap<_, _>>();
    let mut concrete_types = BTreeSet::new();
    for function in functions {
        collect_concrete_types(&function.return_type, &mut concrete_types);
        for (_, ty, _) in &function.locals {
            collect_concrete_types(ty, &mut concrete_types);
        }
        for value in &function.values {
            collect_concrete_types(&value.ty, &mut concrete_types);
        }
    }
    let mut output = metadata
        .layouts
        .iter()
        .filter(|layout| layout.generic_params.is_empty())
        .cloned()
        .collect::<Vec<_>>();
    let mut emitted = output
        .iter()
        .map(|layout| layout.name.clone())
        .collect::<BTreeSet<_>>();
    for ty in concrete_types {
        let Type::Vega { head, args, .. } = &ty else {
            continue;
        };
        let Some(layout) = generic_layouts.get(head) else {
            continue;
        };
        if layout.generic_params.len() != args.len() {
            return Err(err(
                "<layouts>",
                format!(
                    "{} espera {} argumentos genéricos, recibió {}",
                    head,
                    layout.generic_params.len(),
                    args.len()
                ),
            ));
        }
        let name = type_mangle(&ty)
            .ok_or_else(|| err("<layouts>", format!("sin nombre C para {:?}", ty)))?;
        if !emitted.insert(name.clone()) {
            continue;
        }
        let substitutions = layout
            .generic_params
            .iter()
            .zip(args)
            .map(|(parameter, argument)| {
                type_to_layout(argument).map(|layout| (parameter.name.clone(), layout))
            })
            .collect::<Option<HashMap<_, _>>>()
            .ok_or_else(|| {
                err(
                    "<layouts>",
                    format!("tipo no representable al especializar {}", name),
                )
            })?;
        let specialize_fields = |fields: &[LayoutField]| -> Result<Vec<LayoutField>> {
            fields
                .iter()
                .map(|field| {
                    Some(LayoutField {
                        name: field.name.clone(),
                        ty: substitute_layout_type(&field.ty, &substitutions)?,
                    })
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| err("<layouts>", format!("campo no concretado en {}", name)))
        };
        let kind = match &layout.kind {
            Kind::Struct { fields } => Kind::Struct {
                fields: specialize_fields(fields)?,
            },
            Kind::Enum { variants } => Kind::Enum {
                variants: variants
                    .iter()
                    .map(|variant| {
                        Some(crate::verified_ir::LayoutVariant {
                            name: variant.name.clone(),
                            fields: specialize_fields(&variant.fields).ok()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        err("<layouts>", format!("variante no concretada en {}", name))
                    })?,
            },
            Kind::Opaque { destructor } => Kind::Opaque {
                destructor: destructor.clone(),
            },
        };
        output.push(ResourceTypeLayout {
            name,
            generic_params: Vec::new(),
            derives_copy: layout.derives_copy,
            kind,
        });
    }
    Ok(output)
}

pub fn support_error(resources: &ResourceSsaModule) -> Option<String> {
    use crate::ownership_cfg::OwnershipTerminator as Term;
    use crate::verified_ir::{DestructorContract, ValueOwnership};
    let metadata = &resources.metadata;
    if let Some(declaration) = metadata.declarations.iter().find(|declaration| {
        declaration.kind == crate::resource_ir::ResourceDeclarationKind::Extern
            && declaration.abi == Some(crate::verified_ir::FrontendAbi::Rust)
    }) {
        return Some(format!(
            "ABI Rust para el módulo `{}` no puede emitirse como C; usa --build para compilar llamadas Rust nativas mediante Cargo",
            declaration.name
        ));
    }
    let concrete_layouts = match specialized_resource_layouts(metadata, &resources.functions) {
        Ok(layouts) => layouts,
        Err(error) => return Some(error.message),
    };
    if let Some(declaration) = metadata.declarations.iter().find(|declaration| {
        let supported_nominal = matches!(
            declaration.kind,
            crate::resource_ir::ResourceDeclarationKind::Struct
                | crate::resource_ir::ResourceDeclarationKind::Enum
        ) && concrete_layouts.iter().any(|layout| {
            (layout.name == declaration.name
                || layout.name.starts_with(&format!("{}_", declaration.name)))
                && matches!(
                    layout.kind,
                    crate::resource_ir::ResourceTypeLayoutKind::Struct { .. }
                        | crate::resource_ir::ResourceTypeLayoutKind::Enum { .. }
                )
        });
        !matches!(
            declaration.kind,
            crate::resource_ir::ResourceDeclarationKind::Import
                | crate::resource_ir::ResourceDeclarationKind::Extern
                | crate::resource_ir::ResourceDeclarationKind::Trait
                | crate::resource_ir::ResourceDeclarationKind::Impl
        ) && !supported_nominal
    }) {
        return Some(format!(
            "declaración {:?} '{}' sin lowering C Resource SSA",
            declaration.kind, declaration.name
        ));
    }
    if let Some(layout) = concrete_layouts.iter().find(|layout| {
        matches!(
            &layout.kind,
            crate::resource_ir::ResourceTypeLayoutKind::Opaque {
                destructor: DestructorContract::RustNative { .. }
            }
        )
    }) {
        return Some(format!(
            "layout '{}' requiere especialización o destructor no ejecutable desde C",
            layout.name
        ));
    }
    fn collect_map_lists(ty: &Type, output: &mut BTreeSet<Type>) {
        if let Some((key, value)) = map_types(ty) {
            collect_map_lists(key, output);
            collect_map_lists(value, output);
        } else if let Some(element) = list_element_type(ty) {
            if is_supported_list(ty) {
                output.insert(ty.clone());
            }
            collect_map_lists(element, output);
        }
    }

    let mut auxiliary_lists = BTreeSet::new();
    for function in &resources.functions {
        for expression in &function.values {
            if is_supported_map(&expression.ty) {
                collect_map_lists(&expression.ty, &mut auxiliary_lists);
            }
            if let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                ..
            } = &expression.kind
            {
                if matches!(name.as_str(), "keys" | "values")
                    && function.values.iter().any(|receiver_value| {
                        receiver_value.id == *receiver && is_supported_map(&receiver_value.ty)
                    })
                    && is_supported_list(&expression.ty)
                {
                    auxiliary_lists.insert(expression.ty.clone());
                    collect_map_lists(&expression.ty, &mut auxiliary_lists);
                }
            }
        }
        for (_, ty, _) in &function.locals {
            if is_supported_map(ty) {
                collect_map_lists(ty, &mut auxiliary_lists);
            }
        }
        if is_supported_map(&function.return_type) {
            collect_map_lists(&function.return_type, &mut auxiliary_lists);
        }
    }
    let opaque_names = metadata
        .layouts
        .iter()
        .map(|layout| layout.name.as_str())
        .collect::<BTreeSet<_>>();
    let struct_names = metadata
        .layouts
        .iter()
        .filter(|layout| {
            matches!(
                &layout.kind,
                crate::resource_ir::ResourceTypeLayoutKind::Struct { .. }
            )
        })
        .map(|layout| layout.name.clone())
        .collect::<BTreeSet<_>>();
    let allowed_type = |ty: &Type| match ty {
        Type::String | Type::Bool | Type::I64 | Type::Unit => true,
        Type::Resource(name) => opaque_names.contains(name.as_str()),
        Type::Vega {
            head,
            args,
            ownership,
        } => {
            (*ownership == ValueOwnership::Owned
                && head == "List"
                && args.as_slice() == [Type::I64])
                || is_supported_option(ty)
                || is_supported_result(ty)
                || is_error_type(ty)
                || is_supported_map(ty)
                || is_list_string(ty)
                || (is_supported_recursive_list(ty)
                    && list_elements_have_verified_struct_layout(ty, &struct_names))
                || (is_supported_list(ty) && auxiliary_lists.contains(ty))
                || (is_nominal_owned_type(ty)
                    && *ownership == ValueOwnership::Owned
                    && (opaque_names.contains(head.as_str())
                        || matches!(head.as_str(), "Listener" | "Conn")))
        }
        _ => false,
    };
    let map_rejection = |ty: &Type| match ty {
        Type::Vega { head, args, .. } if head == "Map" && !is_supported_map(ty) => Some(
            if args
                .first()
                .is_some_and(|key| *key != Type::I64 && *key != Type::String)
            {
                format!(
                    "Map key type {:?} has no verified Hash/Eq implementation in Resource SSA C",
                    args.first()
                )
            } else {
                format!(
                    "Map value type {:?} has no verified Resource SSA C lowering",
                    args.get(1)
                )
            },
        ),
        _ => None,
    };
    let known_functions = resources
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect::<BTreeSet<_>>();
    for resource in &resources.functions {
        if let Some((_, ty, _)) = resource
            .locals
            .iter()
            .find(|(_, ty, _)| map_rejection(ty).is_some())
        {
            return map_rejection(ty);
        }
        if let Some(reason) = map_rejection(&resource.owner_model.return_type) {
            return Some(reason);
        }
        if resource
            .locals
            .iter()
            .any(|(_, ty, mode)| is_supported_map(ty) && *mode == Some(ParamMode::Mut))
        {
            return Some("parámetros Map mut no tienen lowering C".into());
        }
        if !allowed_type(&resource.owner_model.return_type) {
            return Some(format!(
                "retorno no soportado en '{}': {:?}",
                resource.name, resource.owner_model.return_type
            ));
        }
        if let Some((local, ty, _)) = resource.locals.iter().find(|(_, ty, _)| !allowed_type(ty)) {
            return Some(format!(
                "local {} de '{}' tiene tipo no soportado: {:?}",
                local.0, resource.name, ty
            ));
        }
        for expression in &resource.values {
            if !allowed_type(&expression.ty) {
                return Some(format!(
                    "ValueId {} de '{}' tiene tipo no soportado: {:?}",
                    expression.id.0, resource.name, expression.ty
                ));
            }
            match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Bool(_)
                | crate::resource_ir::ResourceValueOperation::I64(_)
                | crate::resource_ir::ResourceValueOperation::String(_)
                | crate::resource_ir::ResourceValueOperation::Local(_) => {}
                crate::resource_ir::ResourceValueOperation::Symbol(name)
                    if name == "unit" && expression.ty == Type::Unit => {}
                crate::resource_ir::ResourceValueOperation::Symbol(name)
                    if name == "None" && is_supported_option(&expression.ty) => {}
                crate::resource_ir::ResourceValueOperation::Symbol(name)
                    if concrete_layouts.iter().any(|layout| {
                        Some(layout.name.as_str()) == type_mangle(&expression.ty).as_deref()
                            && matches!(&layout.kind, crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } if variants.iter().any(|variant| variant.name == *name && variant.fields.is_empty()))
                    }) => {}
                crate::resource_ir::ResourceValueOperation::Try(operand) => {
                    let operand_type = resource_value_by_id(resource, *operand)
                        .map(|value| &value.ty);
                    let valid_result = operand_type.is_some_and(|ty| {
                        result_types(ty).is_some_and(|(ok, _)| ok == &expression.ty)
                            || option_payload_type(ty) == Some(&expression.ty)
                    });
                    let has_cfg_terminator = resource.blocks.iter().any(|block| {
                        matches!(&block.terminator, Term::Try { operand: value, .. } if value == operand)
                    });
                    if !valid_result || !has_cfg_terminator {
                        return Some(format!(
                            "Try ValueId {} no tiene Option/Result tipado y terminador CFG verificado",
                            expression.id.0
                        ));
                    }
                }
                crate::resource_ir::ResourceValueOperation::Field { .. } => {
                    let supported_move = expression.access == crate::resource_ir::ResourceAccess::Own
                        && (c_move_symbol(&expression.ty).is_some()
                            || matches!(expression.ty, Type::Bool | Type::I64));
                    let supported_read = expression.access == crate::resource_ir::ResourceAccess::Read
                        && matches!(expression.ty, Type::String | Type::Bool | Type::I64);
                    let projection_prefix = expression.access == crate::resource_ir::ResourceAccess::Read
                        && is_nominal_owned_type(&expression.ty)
                        && resource.values.iter().any(|candidate| {
                            matches!(candidate.kind, crate::resource_ir::ResourceValueOperation::Field { base, .. } if base == expression.id)
                        });
                    let verified_mutation = expression.access == crate::resource_ir::ResourceAccess::Mut
                        && resource.blocks.iter().any(|block| block.instructions.iter().any(|instruction| matches!(instruction, ResourceInstruction::AssignPlace { target, .. } if *target == expression.id)));
                    let verified_mut_argument = expression.access == crate::resource_ir::ResourceAccess::Mut
                        && resource.values.iter().any(|call| {
                            let crate::resource_ir::ResourceValueOperation::Call {
                                callee: crate::resource_ir::ResourceCallable::Named(name),
                                arguments,
                                ..
                            } = &call.kind else { return false; };
                            let Some(index) = arguments.iter().position(|argument| *argument == expression.id) else { return false; };
                            resources.functions.iter().find(|function| function.name == *name)
                                .and_then(|function| function.params.get(index))
                                .is_some_and(|parameter| parameter.mode == ParamMode::Mut)
                        });
                    let mutation_projection_prefix = expression.access == crate::resource_ir::ResourceAccess::Mut
                        && resource.blocks.iter().any(|block| {
                            block.instructions.iter().any(|instruction| {
                                let ResourceInstruction::AssignPlace { target, .. } = instruction else { return false; };
                                let mut current = *target;
                                loop {
                                    if current == expression.id { return true; }
                                    let Some(crate::resource_ir::ResourceValue { kind: crate::resource_ir::ResourceValueOperation::Field { base, .. }, .. }) = resource.values.iter().find(|candidate| candidate.id == current) else { break; };
                                    current = *base;
                                }
                                false
                            })
                        });
                    if !supported_move && !supported_read && !projection_prefix && !verified_mutation && !verified_mut_argument && !mutation_projection_prefix {
                        return Some(format!(
                            "campo ValueId {} sin lowering C de lectura/movimiento verificado (tipo {:?}, acceso {:?})",
                            expression.id.0, expression.ty, expression.access
                        ));
                    }
                }
                crate::resource_ir::ResourceValueOperation::List(items) => {
                    let element_type = list_element_type(&expression.ty);
                    if !is_supported_list(&expression.ty)
                        || items.iter().any(|item| {
                            resource_value_by_id(resource, *item)
                                .is_none_or(|element| Some(&element.ty) != element_type)
                        })
                    {
                        return Some(format!(
                            "literal List ValueId {} no coincide con su tipo de elemento soportado",
                            expression.id.0
                        ));
                    }
                }
                crate::resource_ir::ResourceValueOperation::Map(entries) => {
                    if !is_supported_map(&expression.ty)
                        || entries.iter().any(|(key, value)| {
                            resource_value_by_id(resource, *key)
                                .is_none_or(|key| map_key_type(&expression.ty) != Some(&key.ty))
                                || resource_value_by_id(resource, *value)
                                    .is_none_or(|value| {
                                        map_value_type(&expression.ty) != Some(&value.ty)
                                    })
                        })
                    {
                        return Some(format!(
                            "literal Map ValueId {} no coincide con los tipos concretos admitidos",
                            expression.id.0
                        ));
                    }
                }
                crate::resource_ir::ResourceValueOperation::Index { base, index } => {
                    let base_type = resource.values.iter().find(|candidate| candidate.id == *base).map(|base| &base.ty);
                    let index_type = resource_value_by_id(resource, *index)
                        .map(|index| &index.ty);
                    let list_index = base_type
                        == Some(&Type::Vega {
                            head: "List".into(),
                            args: vec![Type::I64],
                            ownership: ValueOwnership::Owned,
                        })
                        && index_type == Some(&Type::I64)
                        && expression.ty == Type::I64;
                    let map_index =
                        base_type
                            .and_then(|ty| map_types(ty))
                            .is_some_and(|(key, value)| {
                                let is_mutation_target = expression.access == crate::resource_ir::ResourceAccess::Mut
                                    && resource.blocks.iter().any(|block| {
                                        block.instructions.iter().any(|instruction| {
                                            matches!(
                                                instruction,
                                                ResourceInstruction::MapInsert {
                                                    container, key, ..
                                                } if container == base && key == index
                                            )
                                        })
                                    });
                                Some(key) == index_type
                                    && value == &expression.ty
                                    && (matches!(value, Type::I64 | Type::Bool)
                                        || (is_mutation_target && supported_map_value(value))
                                        || (*value == Type::String
                                            && (expression.access == crate::resource_ir::ResourceAccess::Read
                                                || is_mutation_target)))
                            });
                    if !list_index && !map_index {
                        return Some(format!(
                            "Index ValueId {} no coincide con List[Int] o Map[Key, Value] (base={base_type:?}, índice={index_type:?}, resultado={:?}, acceso={:?})",
                            expression.id.0, expression.ty, expression.access
                        ));
                    }
                }
                crate::resource_ir::ResourceValueOperation::Unary { .. } => {
                    if !matches!(expression.ty, Type::Bool | Type::I64) {
                        return Some(format!("Unary ValueId {} no soportado", expression.id.0));
                    }
                }
                crate::resource_ir::ResourceValueOperation::Binary { op, left, right } => {
                    let Some(left) = resource.values.iter().find(|candidate| candidate.id == *left) else {
                        return Some(format!(
                            "Binary ValueId {} referencia operando izquierdo inexistente",
                            expression.id.0
                        ));
                    };
                    let Some(right) = resource.values.iter().find(|candidate| candidate.id == *right) else {
                        return Some(format!(
                            "Binary ValueId {} referencia operando derecho inexistente",
                            expression.id.0
                        ));
                    };
                    let string_binary = left.ty == Type::String
                        && right.ty == Type::String
                        && matches!(
                            op,
                            FrontendBinaryOp::Add | FrontendBinaryOp::Eq | FrontendBinaryOp::Ne
                        )
                        && (expression.ty == Type::String || expression.ty == Type::Bool);
                    let integer_binary = left.ty == Type::I64
                        && right.ty == Type::I64
                        && matches!(
                            op,
                            FrontendBinaryOp::Add
                                | FrontendBinaryOp::Sub
                                | FrontendBinaryOp::Mul
                                | FrontendBinaryOp::Div
                                | FrontendBinaryOp::Rem
                                | FrontendBinaryOp::Eq
                                | FrontendBinaryOp::Ne
                                | FrontendBinaryOp::Lt
                                | FrontendBinaryOp::Le
                                | FrontendBinaryOp::Gt
                                | FrontendBinaryOp::Ge
                        );
                    let boolean_binary = left.ty == Type::Bool
                        && right.ty == Type::Bool
                        && expression.ty == Type::Bool
                        && matches!(op, FrontendBinaryOp::And | FrontendBinaryOp::Or);
                    if !string_binary && !integer_binary && !boolean_binary {
                        return Some(format!(
                            "Binary ValueId {} no soportado: {:?} {:?} {:?}",
                            expression.id.0, left.ty, op, right.ty
                        ));
                    }
                }
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Named(name),
                    arguments,
                    argument_modes,
                    expected_argument_types,
                    ..
                } => {
                    let concrete_name = type_mangle(&expression.ty);
                    let struct_layout = concrete_layouts.iter().find(|layout| {
                        Some(layout.name.as_str()) == concrete_name.as_deref()
                            && matches!(&expression.ty, Type::Vega { head, .. } if head == name)
                            && matches!(layout.kind, crate::resource_ir::ResourceTypeLayoutKind::Struct { .. })
                    });
                    let enum_variant = concrete_layouts.iter().find_map(|layout| {
                        (Some(layout.name.as_str()) == concrete_name.as_deref())
                            .then(|| match &layout.kind {
                                crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } => {
                                    variants.iter().find(|variant| variant.name == *name)
                                }
                                _ => None,
                            })
                            .flatten()
                    });
                    let result_constructor = matches!(name.as_str(), "Ok" | "Err")
                        && is_supported_result(&expression.ty);
                    let option_constructor = name == "Some" && is_supported_option(&expression.ty);
                    let standard_to_string = name == "to_string"
                        && expression.ty == Type::String
                        && arguments.len() == 1
                        && resource.values.iter().find(|candidate| candidate.id == arguments[0]).is_some_and(
                            |argument| matches!(argument.ty, Type::String | Type::Bool | Type::I64),
                        );
                    let standard_fs_call = matches!(
                        name.as_str(),
                        "fs.exists"
                            | "fs.read_to_string"
                            | "fs.write"
                            | "fs::exists"
                            | "fs::read_to_string"
                            | "fs::write"
                    );
                    let standard_net_call = matches!(name.as_str(), "net.listen" | "net::listen")
                        && arguments.len() == 2
                        && argument_modes.as_slice() == [ParamMode::Read, ParamMode::Read]
                        && expected_argument_types.as_slice() == [Type::String, Type::I64]
                        && matches!(result_types(&expression.ty), Some((Type::Vega { head, .. }, error)) if head == "Listener" && is_error_type(error));
                    let error_constructor = name == "error" && is_error_type(&expression.ty);
                    if name != "print"
                        && !standard_fs_call
                        && !standard_net_call
                        && !standard_to_string
                        && !error_constructor
                        && struct_layout.is_none()
                        && enum_variant.is_none()
                        && !result_constructor
                        && !option_constructor
                        && !known_functions.contains(name.as_str())
                        && !metadata.external_calls.contains(name)
                    {
                        return Some(format!(
                            "llamada '{}' sin cuerpo Vega, constructor Struct/Result ni contrato externo",
                            name
                        ));
                    }
                    if let Some(variant) = enum_variant {
                        if variant.fields.len() != arguments.len()
                            || variant
                                .fields
                                .iter()
                                .zip(arguments)
                                .any(|(field, argument)| {
                                    layout_type_resource_type(&field.ty).as_ref()
                                        != resource_value_by_id(resource, *argument)
                                            .map(|value| &value.ty)
                                })
                        {
                            return Some(format!(
                                "constructor de enum '{}' no coincide con payload tipado",
                                name
                            ));
                        }
                    }
                    if result_constructor {
                        let Some((ok, error)) = result_types(&expression.ty) else {
                            return Some(format!(
                                "constructor Result '{}' sin tipos concretos",
                                name
                            ));
                        };
                        let expected = if name == "Ok" { ok } else { error };
                        if arguments.len() != 1
                            || resource_value_by_id(resource, arguments[0])
                                .is_none_or(|argument| &argument.ty != expected)
                        {
                            return Some(format!(
                                "constructor Result::{} no coincide con el payload verificado",
                                name
                            ));
                        }
                    }
                    if option_constructor {
                        let Some(payload) = option_payload_type(&expression.ty) else {
                            return Some("constructor Option::Some sin payload concreto".into());
                        };
                        if arguments.len() != 1
                            || resource_value_by_id(resource, arguments[0])
                                .is_none_or(|argument| &argument.ty != payload)
                        {
                            return Some(
                                "constructor Option::Some no coincide con el payload verificado"
                                    .into(),
                            );
                        }
                    }
                    if let Some(layout) = struct_layout {
                        let crate::resource_ir::ResourceTypeLayoutKind::Struct { fields } = &layout.kind else {
                            unreachable!()
                        };
                        if !matches!(
                            &expression.ty,
                            Type::Vega {
                                head,
                                ownership: ValueOwnership::Owned,
                                ..
                            } if head == name
                        ) || fields.len() != arguments.len()
                            || fields.iter().zip(arguments).any(|(field, argument)| {
                                layout_type_resource_type(&field.ty).as_ref()
                                    != resource_value_by_id(resource, *argument)
                                        .map(|value| &value.ty)
                            })
                        {
                            return Some(format!(
                                "constructor Struct '{}' no coincide con su layout tipado",
                                name
                            ));
                        }
                    }
                    if metadata.external_calls.contains(name)
                        && arguments.iter().any(|argument| {
                            resource_value_by_id(resource, *argument)
                                .is_some_and(|argument| {
                                    is_list_i64(&argument.ty) || is_supported_map(&argument.ty)
                                })
                        })
                    {
                        return Some(format!(
                            "List[Int] y Map[Int, Int] no se cruzan por llamadas externas C en '{}'",
                            name
                        ));
                    }
                }
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                    arguments,
                    receiver_mode,
                    argument_modes,
                    expected_argument_types,
                    ..
                } => {
                    let Some(receiver) = resource.values.iter().find(|candidate| candidate.id == *receiver) else {
                        return Some(format!(
                            "método List ValueId {} referencia un receptor inexistente",
                            expression.id.0
                        ));
                    };
                    let args_are_i64 = arguments.iter().all(|argument| {
                        resource_value_by_id(resource, *argument)
                            .is_some_and(|argument| argument.ty == Type::I64)
                    });
                    let map_key = map_key_type(&receiver.ty);
                    let args_match_map_key = arguments.len() == 1
                        && map_key.is_some_and(|key| {
                            resource_value_by_id(resource, arguments[0])
                                .is_some_and(|argument| &argument.ty == key)
                        });
                    let supported = is_list_i64(&receiver.ty)
                        && match name.as_str() {
                            "len" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::I64
                            }
                            "is_empty" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::Bool
                            }
                            "contains" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.len() == 1
                                    && args_are_i64
                                    && expression.ty == Type::Bool
                            }
                            "get" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.len() == 1
                                    && args_are_i64
                                    && is_option_i64(&expression.ty)
                            }
                            "clone" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && is_list_i64(&expression.ty)
                            }
                            "push" | "append" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.len() == 1
                                    && args_are_i64
                                    && expression.ty == Type::Unit
                            }
                            "pop" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && is_option_i64(&expression.ty)
                            }
                            "clear" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && expression.ty == Type::Unit
                            }
                            _ => false,
                        };
                    let supported_list_string = is_list_string(&receiver.ty)
                        && match name.as_str() {
                            "get" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.len() == 1
                                    && args_are_i64
                                    && option_payload_type(&expression.ty) == Some(&Type::String)
                            }
                            "len" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::I64
                            }
                            "is_empty" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::Bool
                            }
                            "contains" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.len() == 1
                                    && resource_value_by_id(resource, arguments[0])
                                        .is_some_and(|argument| argument.ty == Type::String)
                                    && expression.ty == Type::Bool
                            }
                            "push" | "append" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.len() == 1
                                    && resource_value_by_id(resource, arguments[0])
                                        .is_some_and(|argument| argument.ty == Type::String)
                                    && expression.ty == Type::Unit
                            }
                            "pop" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && option_payload_type(&expression.ty) == Some(&Type::String)
                            }
                            "clear" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && expression.ty == Type::Unit
                            }
                            _ => false,
                        };
                    let supported_generic_list = is_supported_list(&receiver.ty)
                        && (is_supported_recursive_list(&receiver.ty)
                            || auxiliary_lists.contains(&receiver.ty))
                        && !is_list_i64(&receiver.ty)
                        && !is_list_string(&receiver.ty)
                        && match name.as_str() {
                            "len" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::I64
                            }
                            "is_empty" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::Bool
                            }
                            "push" | "append" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.len() == 1
                                    && resource.values.iter().find(|candidate| candidate.id == arguments[0]).is_some_and(
                                        |argument| {
                                            list_element_type(&receiver.ty) == Some(&argument.ty)
                                        },
                                    )
                                    && expression.ty == Type::Unit
                            }
                            "clear" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && expression.ty == Type::Unit
                            }
                            _ => false,
                        };
                    let supported_map = is_supported_map(&receiver.ty)
                        && match name.as_str() {
                            "clone" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == receiver.ty
                            }
                            "get" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && args_match_map_key
                                    && option_payload_type(&expression.ty)
                                        == map_value_type(&receiver.ty)
                                    && map_value_type(&receiver.ty)
                                        .is_some_and(supports_map_option_value)
                                    && is_supported_option(&expression.ty)
                            }
                            "contains_key" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && args_match_map_key
                                    && expression.ty == Type::Bool
                            }
                            "keys" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && if map_key == Some(&Type::String) {
                                        is_list_string(&expression.ty)
                                    } else {
                                        is_list_i64(&expression.ty)
                                    }
                            }
                            "values" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && list_element_type(&expression.ty)
                                        == map_value_type(&receiver.ty)
                                    && is_supported_list(&expression.ty)
                            }
                            "len" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::I64
                            }
                            "is_empty" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::Bool
                            }
                            "insert" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.len() == 2
                                    && map_key.is_some_and(|key| {
                                        resource_value_by_id(resource, arguments[0])
                                            .is_some_and(|argument| &argument.ty == key)
                                    })
                                    && resource.values.iter().find(|candidate| candidate.id == arguments[1]).is_some_and(
                                        |argument| {
                                            map_value_type(&receiver.ty) == Some(&argument.ty)
                                        },
                                    )
                                    && expression.ty == Type::Unit
                            }
                            "remove" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && args_match_map_key
                                    && option_payload_type(&expression.ty)
                                        == map_value_type(&receiver.ty)
                                    && map_value_type(&receiver.ty)
                                        .is_some_and(supports_map_option_value)
                                    && is_supported_option(&expression.ty)
                            }
                            "clear" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && expression.ty == Type::Unit
                            }
                            _ => false,
                        };
                    let supported_option = is_supported_option(&receiver.ty)
                        && arguments.is_empty()
                        && match name.as_str() {
                            "is_some" => expression.ty == Type::Bool,
                            "is_none" => expression.ty == Type::Bool,
                            "unwrap" => option_payload_type(&receiver.ty) == Some(&expression.ty),
                            _ => false,
                        };
                    let supported_result = is_supported_result(&receiver.ty)
                        && arguments.is_empty()
                        && match name.as_str() {
                            "is_ok" | "is_err" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && expression.ty == Type::Bool
                            }
                            "unwrap" => {
                                *receiver_mode == Some(ParamMode::Own)
                                    && result_types(&receiver.ty)
                                        .is_some_and(|(ok, _)| ok == &expression.ty)
                            }
                            _ => false,
                        };
                    let supported_string_to_int = receiver.ty == Type::String
                        && name == "to_int"
                        && arguments.is_empty()
                        && matches!(result_types(&expression.ty), Some((Type::I64, error)) if is_error_type(error));
                    let supported_string_len = receiver.ty == Type::String
                        && name == "len"
                        && arguments.is_empty()
                        && *receiver_mode == Some(ParamMode::Read)
                        && expression.ty == Type::I64;
                    let supported_net_method = match (&receiver.ty, name.as_str()) {
                        (Type::Vega { head, .. }, "accept") if head == "Listener" => {
                            *receiver_mode == Some(ParamMode::Mut)
                                && arguments.is_empty()
                                && matches!(result_types(&expression.ty), Some((Type::Vega { head, .. }, error)) if head == "Conn" && is_error_type(error))
                        }
                        (Type::Vega { head, .. }, "read_request") if head == "Conn" => {
                            *receiver_mode == Some(ParamMode::Mut)
                                && arguments.is_empty()
                                && matches!(result_types(&expression.ty), Some((Type::Vega { head, .. }, error)) if head == "Request" && is_error_type(error))
                        }
                        (Type::Vega { head, .. }, "respond") if head == "Conn" => {
                            *receiver_mode == Some(ParamMode::Mut)
                                && arguments.len() == 2
                                && argument_modes.as_slice() == [ParamMode::Read, ParamMode::Read]
                                && expected_argument_types.as_slice() == [Type::I64, Type::String]
                                && matches!(result_types(&expression.ty), Some((Type::Unit, error)) if is_error_type(error))
                        }
                        _ => false,
                    };
                    let external_handle_method = external_method_name(
                        &metadata.external_calls,
                        &receiver.ty,
                        name,
                    )
                    .is_some()
                        && is_nominal_owned_type(&receiver.ty)
                        && matches!(receiver_mode, Some(ParamMode::Read | ParamMode::Mut | ParamMode::Own))
                        && match &expression.kind {
                            crate::resource_ir::ResourceValueOperation::Call {
                                argument_modes,
                                expected_argument_types,
                                ..
                            } => arguments.len() == argument_modes.len()
                                && arguments.len() == expected_argument_types.len(),
                            _ => false,
                        };
                    let concrete_method = match &receiver.ty {
                        Type::Vega { head, .. } => {
                            known_functions.contains(format!("{}.{}", head, name).as_str())
                        }
                        _ => false,
                    };
                    if !supported
                        && !supported_list_string
                        && !supported_generic_list
                        && !supported_map
                        && !supported_option
                        && !supported_result
                        && !supported_string_to_int
                        && !supported_string_len
                        && !supported_net_method
                        && !external_handle_method
                        && !concrete_method
                    {
                        return Some(format!(
                            "método C {} no soportado o con firma incompatible (receptor {:?}, símbolos externos {:?})",
                            name, receiver.ty, metadata.external_calls
                        ));
                    }
                }
                other => return Some(format!("expresión {:?} sin lowering C Resource SSA", other)),
            }
        }
        for block in &resource.blocks {
            match &block.terminator {
                Term::Jump(_) | Term::Branch { .. } | Term::Return(_) | Term::Unreachable => {}
                Term::Try {
                    operand,
                    error_conversion,
                    ..
                }
                | Term::Propagate {
                    operand,
                    error_conversion,
                    ..
                } => {
                    let operand_type =
                        resource_value_by_id(resource, *operand).map(|value| &value.ty);
                    let option_propagation = operand_type.is_some_and(|ty| {
                        option_payload_type(ty) == Some(&Type::I64)
                            && option_payload_type(&resource.owner_model.return_type)
                                == Some(&Type::I64)
                    });
                    let result_propagation = operand_type.is_some_and(is_supported_result)
                        && result_types(&resource.owner_model.return_type).is_some_and(
                            |(_, destination_error)| {
                                operand_type.and_then(result_types).is_some_and(
                                    |(_, source_error)| {
                                        source_error == destination_error
                                            || error_conversion.as_ref().is_some_and(|conversion| {
                                                conversion.source == *source_error
                                                    && conversion.destination == *destination_error
                                                    && metadata.from_conversions.iter().any(
                                                        |candidate| {
                                                            candidate.source == *source_error
                                                                && candidate.destination
                                                                    == *destination_error
                                                                && candidate.function
                                                                    == conversion.function
                                                        },
                                                    )
                                            })
                                    },
                                )
                            },
                        );
                    let valid_operand = option_propagation || result_propagation;
                    let valid_return = valid_operand;
                    if !valid_operand || !valid_return {
                        return Some(format!(
                            "propagación ? de '{}' requiere Result C con tipo de error compatible",
                            resource.name
                        ));
                    }
                }
                Term::Match {
                    scrutinee, arms, ..
                } => {
                    let valid = resource_value_by_id(resource, *scrutinee).is_some_and(|value| {
                        if let Some((ok_type, error_type)) = result_types(&value.ty) {
                            let mut seen_ok = false;
                            let mut seen_err = false;
                            let mut seen_wildcard = false;
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Variant { name, args }
                                    if (name == "Ok" || name == "Err") && args.len() == 1 =>
                                {
                                    let (seen, payload) = if name == "Ok" {
                                        (&mut seen_ok, ok_type)
                                    } else {
                                        (&mut seen_err, error_type)
                                    };
                                    if *seen {
                                        return false;
                                    }
                                    *seen = true;
                                    match &args[0] {
                                        crate::verified_ir::FrontendPattern::Wildcard => true,
                                        crate::verified_ir::FrontendPattern::Bind(local) => {
                                            resource
                                                .locals
                                                .get(local.0 as usize)
                                                .is_some_and(|(_, ty, _)| ty == payload)
                                        }
                                        _ => false,
                                    }
                                }
                                crate::verified_ir::FrontendPattern::Wildcard if !seen_wildcard => {
                                    seen_wildcard = true;
                                    true
                                }
                                _ => false,
                            })
                        } else if is_option_i64(&value.ty) {
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Wildcard => true,
                                crate::verified_ir::FrontendPattern::Variant { name, args } => {
                                    (name == "Some"
                                        && args.len() == 1
                                        && matches!(
                                            args.first(),
                                            Some(
                                                crate::verified_ir::FrontendPattern::Bind(_)
                                                    | crate::verified_ir::FrontendPattern::Wildcard
                                            )
                                        ))
                                        || (name == "None" && args.is_empty())
                                }
                                _ => false,
                            })
                        } else if let Some(payload) = option_payload_type(&value.ty)
                            .filter(|_| is_supported_option(&value.ty))
                        {
                            let mut seen_some = false;
                            let mut seen_none = false;
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Wildcard => true,
                                crate::verified_ir::FrontendPattern::Variant { name, args }
                                    if name == "Some" && args.len() == 1 && !seen_some =>
                                {
                                    seen_some = true;
                                    match &args[0] {
                                        crate::verified_ir::FrontendPattern::Wildcard => true,
                                        crate::verified_ir::FrontendPattern::Bind(local) => {
                                            resource
                                                .locals
                                                .get(local.0 as usize)
                                                .is_some_and(|(_, ty, _)| ty == payload)
                                        }
                                        _ => false,
                                    }
                                }
                                crate::verified_ir::FrontendPattern::Variant { name, args }
                                    if name == "None" && args.is_empty() && !seen_none =>
                                {
                                    seen_none = true;
                                    true
                                }
                                _ => false,
                            })
                        } else if let Some(enum_layout) = concrete_layouts.iter().find(|layout| {
                            Some(layout.name.as_str()) == type_mangle(&value.ty).as_deref()
                                && matches!(
                                    layout.kind,
                                    crate::resource_ir::ResourceTypeLayoutKind::Enum { .. }
                                )
                        }) {
                            let crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } =
                                &enum_layout.kind
                            else {
                                unreachable!()
                            };
                            let mut seen = BTreeSet::new();
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Wildcard => true,
                                crate::verified_ir::FrontendPattern::Variant { name, args } => {
                                    let Some(variant) =
                                        variants.iter().find(|variant| variant.name == *name)
                                    else {
                                        return false;
                                    };
                                    if !seen.insert(name) || args.len() != variant.fields.len() {
                                        return false;
                                    }
                                    args.iter().zip(&variant.fields).all(|(argument, field)| {
                                        match argument {
                                            crate::verified_ir::FrontendPattern::Wildcard => true,
                                            crate::verified_ir::FrontendPattern::Bind(local) => {
                                                resource.locals.get(local.0 as usize).is_some_and(
                                                    |(_, ty, _)| {
                                                        layout_type_resource_type(&field.ty)
                                                            .as_ref()
                                                            == Some(ty)
                                                    },
                                                )
                                            }
                                            _ => false,
                                        }
                                    })
                                }
                                _ => false,
                            })
                        } else {
                            false
                        }
                    });
                    if !valid {
                        return Some(format!(
                            "Match de '{}' fuera del subconjunto Option[Int]/Result",
                            resource.name
                        ));
                    }
                }
                Term::ForNext {
                    iterable, pattern, ..
                } => {
                    let list_type =
                        resource_value_by_id(resource, *iterable).map(|value| &value.ty);
                    let element_type = list_type.and_then(list_element_type);
                    let supported_list = list_type.is_some_and(is_list_i64)
                        || element_type.is_some_and(is_nominal_owned_type);
                    let valid_pattern = match pattern {
                        crate::verified_ir::FrontendPattern::Wildcard => true,
                        crate::verified_ir::FrontendPattern::Bind(local) => resource
                            .locals
                            .get(local.0 as usize)
                            .is_some_and(|(_, ty, _)| Some(ty) == element_type),
                        _ => false,
                    };
                    let supported_strings = list_type.is_some_and(is_list_string);
                    if (!supported_list && !supported_strings) || !valid_pattern {
                        return Some(format!(
                            "ForNext de '{}' fuera del subconjunto List[Int]/List[Struct] verificado",
                            resource.name
                        ));
                    }
                }
            }
            for instruction in &block.instructions {
                let supported = match instruction {
                    ResourceInstruction::Allocate {
                        value,
                        kind: crate::resource_ir::ContainerKind::List,
                        ..
                    } => resource_value_by_id(resource, *value)
                        .is_some_and(|value| is_supported_list(&value.ty)),
                    ResourceInstruction::Allocate {
                        value,
                        kind: crate::resource_ir::ContainerKind::Map,
                        ..
                    } => resource_value_by_id(resource, *value)
                        .is_some_and(|value| is_supported_map(&value.ty)),
                    ResourceInstruction::ConstructStruct { .. }
                    | ResourceInstruction::ConstructResult { .. }
                    | ResourceInstruction::AllocateString { .. }
                    | ResourceInstruction::InitializeOwner { .. }
                    | ResourceInstruction::ReadOwner { .. }
                    | ResourceInstruction::MoveOwner { .. }
                    | ResourceInstruction::BorrowOwner { .. }
                    | ResourceInstruction::EndResourceBorrow { .. }
                    | ResourceInstruction::DropOwner { .. }
                    | ResourceInstruction::AssumeVariant { .. }
                    | ResourceInstruction::AssignOwner { .. }
                    | ResourceInstruction::AssignLocal { .. }
                    | ResourceInstruction::Invoke { .. }
                    | ResourceInstruction::Evaluate(_) => true,
                    ResourceInstruction::ListInsert {
                        container,
                        element,
                        id,
                    } => {
                        id.container == *container
                            && id.role == crate::resource_ir::ElementRole::ListValue
                            && resource.values.iter().find(|candidate| candidate.id == *container).is_some_and(
                                |list| {
                                    is_supported_list(&list.ty)
                                        && resource.values.iter().find(|candidate| candidate.id == *element).is_some_and(
                                            |value| {
                                                list_element_type(&list.ty) == Some(&value.ty)
                                            },
                                        )
                                },
                            )
                    }
                    ResourceInstruction::ListClone {
                        call, source: base, ..
                    } => {
                        resource.values.iter().find(|candidate| candidate.id == *call).is_some_and(|call| {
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
                        }) && resource_value_by_id(resource, *base)
                            .is_some_and(|value| is_list_i64(&value.ty))
                    }
                    ResourceInstruction::MapClone { call, source: base, .. } => {
                        resource.values.iter().find(|candidate| candidate.id == *call).is_some_and(|call| {
                            is_supported_map(&call.ty)
                                && matches!(
                                    &call.kind,
                                    crate::resource_ir::ResourceValueOperation::Call {
                                        callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                                        arguments,
                                        receiver_mode: Some(ParamMode::Read),
                                        ..
                                    } if *receiver == *base && name == "clone" && arguments.is_empty()
                                )
                        }) && resource.values.iter().find(|candidate| candidate.id == *base)
                            .is_some_and(|value| is_supported_map(&value.ty))
                    }
                    ResourceInstruction::ListMutate { operation, .. } => matches!(
                        operation,
                        crate::resource_ir::ListOperation::Push
                            | crate::resource_ir::ListOperation::Pop
                            | crate::resource_ir::ListOperation::Clear
                    ),
                    ResourceInstruction::MapInsert {
                        container,
                        key,
                        value,
                        key_id,
                        value_id,
                    } => {
                        key_id.container == *container
                            && value_id.container == *container
                            && key_id.role == crate::resource_ir::ElementRole::MapKey
                            && value_id.role == crate::resource_ir::ElementRole::MapValue
                            && key_id != value_id
                            && resource_value_by_id(resource, *container)
                                .is_some_and(|map| is_supported_map(&map.ty))
                            && resource_value_by_id(resource, *key)
                                .zip(
                                    resource_value_by_id(resource, *container)
                                        .and_then(|map| map_key_type(&map.ty)),
                                )
                                .is_some_and(|(key, expected)| &key.ty == expected)
                            && resource_value_by_id(resource, *value)
                                .is_some_and(|value| {
                                    resource_value_by_id(resource, *container)
                                        .and_then(|map| map_value_type(&map.ty))
                                        == Some(&value.ty)
                                })
                    }
                    ResourceInstruction::MapRead { call, .. } => resource_value_by_id(resource, *call)
                        .is_some_and(|call| {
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
                        }),
                    ResourceInstruction::ListRead {
                        call,
                        container,
                        operation,
                        arguments,
                        ..
                    } => {
                        let Some(expression) = resource.values.iter().find(|candidate| candidate.id == *call) else {
                            return Some("ListRead ValueId fuera de rango".into());
                        };
                        let Some(list) = resource.values.iter().find(|candidate| candidate.id == *container) else {
                            return Some("ListRead receptor fuera de rango".into());
                        };
                        let crate::resource_ir::ListReadOperation::Get = operation;
                        matches!(
                            &expression.kind,
                            crate::resource_ir::ResourceValueOperation::Call {
                                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                                arguments: call_arguments,
                                ..
                            } if *receiver == *container
                                && name == "get"
                                && call_arguments == arguments
                                && is_list_i64(&list.ty)
                        )
                    }
                    ResourceInstruction::MapMutate { call, .. } => resource_value_by_id(resource, *call)
                        .is_some_and(|call| {
                            matches!(
                                &call.kind,
                                crate::resource_ir::ResourceValueOperation::Call {
                                    callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                                    ..
                                } if resource.values.iter().find(|candidate| candidate.id == *receiver)
                                    .is_some_and(|receiver| is_supported_map(&receiver.ty))
                                    && matches!(name.as_str(), "insert" | "remove" | "clear")
                            )
                        }),
                    ResourceInstruction::BindPattern { source: place, local } => {
                        let root_type = resource.locals.get(place.local.0 as usize).map(|entry| &entry.1);
                        let target_type = resource.locals.get(local.0 as usize).map(|entry| &entry.1);
                        let option_match = root_type.and_then(option_payload_type).zip(target_type).is_some_and(|(payload, target)| payload == target && matches!(place.projections.as_slice(), [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] if variant == "Some"));
                        let enum_match = root_type.zip(target_type).is_some_and(|(root, target)| {
                            let Some(layout_name) = type_mangle(root) else { return false; };
                            let Some(layout) = concrete_layouts.iter().find(|layout| layout.name == layout_name) else { return false; };
                            let crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } = &layout.kind else { return false; };
                            let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] = place.projections.as_slice() else { return false; };
                            variants.iter().find(|item| item.name == *variant).and_then(|item| item.fields.first()).and_then(|field| layout_type_resource_type(&field.ty)).as_ref() == Some(target)
                        });
                        option_match || enum_match || match (root_type.and_then(result_types), target_type, place.projections.as_slice()) {
                            (
                                Some((ok, error)),
                                Some(target),
                                [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }],
                            ) => {
                                (variant == "Ok" && target == ok)
                                    || (variant == "Err" && target == error)
                            }
                            _ => false,
                        }
                    }
                    ResourceInstruction::AssignPlace { target, value } => {
                        resource_value_by_id(resource, *target)
                            .zip(resource.values.iter().find(|candidate| candidate.id == *value))
                            .is_some_and(|(target, value)| {
                                if target.ty != value.ty {
                                    return false;
                                }
                                match &target.kind {
                                    crate::resource_ir::ResourceValueOperation::Index { base, index } => {
                                        resource_value_by_id(resource, *base)
                                            .is_some_and(|base| is_list_i64(&base.ty))
                                            && resource_value_by_id(resource, *index)
                                                .is_some_and(|index| index.ty == Type::I64)
                                            && value.ty == Type::I64
                                    }
                                    crate::resource_ir::ResourceValueOperation::Field { .. } => {
                                        if target.ty.is_resource() {
                                            c_owned_drop(&target.ty).is_some()
                                                && c_move_symbol(&target.ty).is_some()
                                        } else {
                                            matches!(target.ty, Type::Bool | Type::I64)
                                        }
                                    }
                                    _ => false,
                                }
                            })
                    }
                    _ => false,
                };
                if !supported {
                    return Some(format!(
                        "instrucción {:?} sin lowering C Resource SSA para '{}'",
                        instruction, resource.name
                    ));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod generated_drop_tests {
    use super::*;
    use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField, LayoutType};

    #[test]
    fn verified_resource_emission_is_independent_of_frontend_source() {
        let tokens = crate::lexer::Lexer::new(
            "fn main():\n    value = \"resource metadata\"\n    print(value)\n",
        )
        .tokenize()
        .expect("tokens");
        let program = crate::parser::Parser::new(tokens)
            .parse_program()
            .expect("program");
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .expect("verified frontend IR");
        let frontend = module.frontend.as_ref().expect("typed frontend");
        let mut resources =
            crate::resource_ir::lower_and_verify(frontend).expect("verified Resource SSA");
        let low_level = crate::resource_ir::lower_to_low_level(&resources);
        let expected = generate_verified(&low_level).expect("C from canonical Resource SSA");

        crate::resource_ir::verify(&resources).expect("verify before detaching source");
        resources.source = FrontendModule::default();
        let actual = emit_resources(&resources).expect("C emission without frontend source");
        assert_eq!(actual, expected);
    }

    #[test]
    fn struct_drop_clears_owner_before_recursively_dropping_fields() {
        let frontend = FrontendModule {
            functions: Vec::new(),
            declarations: Vec::new(),
            layouts: vec![
                FrontendTypeLayout {
                    name: "Child".into(),
                    generic_params: Vec::new(),
                    derives_copy: false,
                    kind: FrontendTypeLayoutKind::Struct {
                        fields: vec![LayoutField {
                            name: "text".into(),
                            ty: LayoutType::String,
                        }],
                    },
                },
                FrontendTypeLayout {
                    name: "Parent".into(),
                    generic_params: Vec::new(),
                    derives_copy: false,
                    kind: FrontendTypeLayoutKind::Struct {
                        fields: vec![LayoutField {
                            name: "child".into(),
                            ty: LayoutType::Named {
                                name: "Child".into(),
                                args: Vec::new(),
                            },
                        }],
                    },
                },
            ],
            borrow_contracts: Vec::new(),
            external_calls: Vec::new(),
            external_generics: Vec::new(),
            from_conversions: Vec::new(),
            monomorphized_instances: Vec::new(),
        };

        let generated = emit_layout_drop_glue(&frontend.layouts).expect("Drop glue generation");
        let parent = generated
            .split("static inline void lg_drop_Parent(lg_Parent *value) {")
            .nth(1)
            .expect("Parent Drop implementation");

        let clear = parent
            .find("memset(value, 0, sizeof(*value));")
            .expect("owner is invalidated before field destruction");
        let child_drop = parent
            .find("lg_drop_Child(&remaining.f_child);")
            .expect("nested field uses its verified destructor");
        assert!(
            clear < child_drop,
            "owner invalidation must precede recursive Drop"
        );
    }
}
