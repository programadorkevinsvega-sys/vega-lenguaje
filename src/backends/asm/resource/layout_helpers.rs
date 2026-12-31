use super::imports::{
    is_list_type, is_map_i64_i64, is_map_type, is_supported_list_type, is_supported_map_type,
    layout_type, type_suffix, BTreeMap, LayoutType, Type, LIST_I64_WORDS, MAP_I64_WORDS,
    STRING_WORDS, STRUCT_HEADER_WORDS,
};

pub(super) fn map_runtime_name(ty: &Type) -> Option<String> {
    if is_map_i64_i64(ty) {
        Some("lg_map_i64".into())
    } else {
        is_supported_map_type(ty).then(|| format!("lg_{}", type_suffix(ty).unwrap()))
    }
}

pub(super) fn list_runtime_name(ty: &Type) -> Option<String> {
    is_supported_list_type(ty).then(|| format!("lg_{}", type_suffix(ty).unwrap()))
}

pub(super) fn record_words(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    match ty {
        Type::I64 | Type::Bool => Some(1),
        Type::String => Some(STRING_WORDS),
        ty if is_list_type(ty) => Some(LIST_I64_WORDS),
        ty if is_map_type(ty) => Some(MAP_I64_WORDS),
        _ => layout_type(ty).and_then(|layout| layout_words(&layout, plans)),
    }
}

pub(super) fn is_nominal_struct_type(ty: &Type) -> bool {
    matches!(ty, Type::Vega { head, .. } if !matches!(head.as_str(), "List" | "Map" | "Option" | "Result" | "Error" | "Set"))
}

pub(super) fn drop_body_for_layout<'a>(
    layout: &LayoutType,
    plans: &'a BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<&'a crate::drop_glue::DropGlueBody> {
    plans.values().find_map(|plan| plan.functions.get(layout))
}

pub(super) fn layout_words(
    layout: &LayoutType,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    use crate::drop_glue::DropGlueBody;
    match layout {
        LayoutType::Bool
        | LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::I64
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64
        | LayoutType::F32
        | LayoutType::F64
        | LayoutType::Char => Some(1),
        LayoutType::String => Some(STRING_WORDS),
        LayoutType::Named { name, args } if name == "List" => Some(LIST_I64_WORDS),
        LayoutType::Named { name, args } if name == "Map" => Some(MAP_I64_WORDS),
        LayoutType::Named { name, args } if name == "Option" && args.len() == 1 => {
            Some(1 + layout_words(&args[0], plans)?)
        }
        LayoutType::Named { name, args } if name == "Result" && args.len() == 2 => {
            Some(1 + layout_words(&args[0], plans)?.max(layout_words(&args[1], plans)?))
        }
        LayoutType::Named { name, .. } => match drop_body_for_layout(layout, plans)? {
            DropGlueBody::Struct { fields } => {
                fields.iter().try_fold(STRUCT_HEADER_WORDS, |words, field| {
                    words.checked_add(layout_words(&field.ty, plans)?)
                })
            }
            _ if name == "Error" => Some(STRING_WORDS),
            _ => None,
        },
        LayoutType::Unit => Some(0),
        LayoutType::Parameter(_) | LayoutType::View => None,
    }
}

pub(super) fn struct_fields_for_type<'a>(
    ty: &Type,
    plans: &'a BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<&'a [crate::drop_glue::DropFieldCall]> {
    let layout = layout_type(ty)?;
    match drop_body_for_layout(&layout, plans)? {
        crate::drop_glue::DropGlueBody::Struct { fields } => Some(fields),
        _ => None,
    }
}

pub(super) fn is_supported_struct_type(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> bool {
    struct_fields_for_type(ty, plans).is_some_and(|fields| {
        fields.iter().all(|field| match &field.ty {
            LayoutType::String | LayoutType::Bool | LayoutType::I64 => true,
            LayoutType::Named { name, args } if name == "List" && args.len() == 1 => {
                let Some(element) = type_from_layout(&args[0]) else {
                    return false;
                };
                is_supported_list_type(&Type::Vega {
                    head: "List".into(),
                    args: vec![element],
                    ownership: crate::verified_ir::ValueOwnership::Owned,
                })
            }
            LayoutType::Named { name, args } if name == "Map" && args.len() == 2 => {
                let (Some(key), Some(value)) =
                    (type_from_layout(&args[0]), type_from_layout(&args[1]))
                else {
                    return false;
                };
                is_supported_map_type(&Type::Vega {
                    head: "Map".into(),
                    args: vec![key, value],
                    ownership: crate::verified_ir::ValueOwnership::Owned,
                })
            }
            LayoutType::Named { .. } => matches!(
                drop_body_for_layout(&field.ty, plans),
                Some(crate::drop_glue::DropGlueBody::Struct { .. })
            ),
            _ => false,
        })
    })
}

pub(super) fn struct_field_offset(
    ty: &Type,
    name: &str,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<(usize, LayoutType)> {
    let fields = struct_fields_for_type(ty, plans)?;
    let mut offset = STRUCT_HEADER_WORDS;
    for candidate in fields {
        if candidate.name == name {
            return Some((offset, candidate.ty.clone()));
        }
        offset = offset.checked_add(layout_words(&candidate.ty, plans)?)?;
    }
    None
}

pub(super) fn type_from_layout(layout: &LayoutType) -> Option<Type> {
    match layout {
        LayoutType::Unit => Some(Type::Unit),
        LayoutType::Bool => Some(Type::Bool),
        LayoutType::I64 => Some(Type::I64),
        LayoutType::String => Some(Type::String),
        LayoutType::Named { name, args } if name == "Error" && args.is_empty() => {
            Some(Type::Resource("Error".into()))
        }
        LayoutType::Named { name, args } => Some(Type::Vega {
            head: name.clone(),
            args: args
                .iter()
                .map(type_from_layout)
                .collect::<Option<Vec<_>>>()?,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        }),
        _ => None,
    }
}

pub(super) fn record_bytes(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    record_words(ty, plans)?.checked_mul(8)
}

pub(super) fn is_owner_type(ty: &Type) -> bool {
    *ty == Type::String || is_map_type(ty) || is_list_type(ty) || is_nominal_struct_type(ty)
}

pub(super) fn drop_runtime_name(ty: &Type) -> Option<String> {
    if *ty == Type::String {
        Some("lg_string_drop".into())
    } else if is_supported_map_type(ty) {
        Some(format!(
            "{}_drop",
            map_runtime_name(ty).expect("supported Map runtime")
        ))
    } else if is_supported_list_type(ty) {
        Some(format!(
            "{}_drop",
            list_runtime_name(ty).expect("supported List runtime")
        ))
    } else if is_nominal_struct_type(ty) {
        Some(format!("lg_{}_drop", type_suffix(ty)?))
    } else {
        None
    }
}

pub(super) fn clone_runtime_name(ty: &Type) -> Option<String> {
    if *ty == Type::String {
        Some("lg_string_clone".into())
    } else if is_supported_map_type(ty) {
        Some(format!(
            "{}_clone",
            map_runtime_name(ty).expect("supported Map runtime")
        ))
    } else if is_supported_list_type(ty) {
        Some(format!(
            "{}_clone",
            list_runtime_name(ty).expect("supported List runtime")
        ))
    } else {
        None
    }
}
