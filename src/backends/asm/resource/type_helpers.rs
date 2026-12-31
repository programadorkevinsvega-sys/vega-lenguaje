use super::imports::Type;

pub(super) fn is_map_i64_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "Map" && args.as_slice() == [Type::I64, Type::I64]
    )
}

pub(super) fn map_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega { head, args, .. } if head == "Map" && args.len() == 2 => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

pub(super) fn list_element_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega { head, args, .. } if head == "List" && args.len() == 1 => args.first(),
        _ => None,
    }
}

pub(super) fn is_map_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if head == "Map"
    )
}

pub(super) fn is_list_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if head == "List"
    )
}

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

pub(super) fn type_suffix(ty: &Type) -> Option<String> {
    match ty {
        Type::I64 => Some("i64".into()),
        Type::Bool => Some("bool".into()),
        Type::String => Some("string".into()),
        ty if is_list_type(ty) => Some(format!("list_{}", type_suffix(list_element_type(ty)?)?)),
        ty if is_map_type(ty) => {
            let (key, value) = map_types(ty)?;
            Some(format!("map_{}_{}", type_suffix(key)?, type_suffix(value)?))
        }
        Type::Vega { head, args, .. }
            if !matches!(head.as_str(), "Option" | "Result" | "Error" | "Set") =>
        {
            let name = head
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() {
                        ch.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>();
            let arguments = args.iter().map(type_suffix).collect::<Option<Vec<_>>>()?;
            Some(if arguments.is_empty() {
                format!("struct_{name}")
            } else {
                format!("struct_{name}_{}", arguments.join("_"))
            })
        }
        _ => None,
    }
}
