fn is_supported_list_type(ty: &Type) -> bool {
    let Some(element) = list_element_type(ty) else {
        return false;
    };
    match element {
        Type::I64 | Type::Bool | Type::String => true,
        ty if is_nominal_struct_type(ty) => true,
        ty if is_list_type(ty) => is_supported_list_type(ty),
        ty if is_map_type(ty) => is_supported_map_type(ty),
        _ => false,
    }
}

fn is_supported_map_type(ty: &Type) -> bool {
    let Some((key, value)) = map_types(ty) else {
        return false;
    };
    is_map_type(ty)
        && matches!(key, Type::I64 | Type::String)
        && match value {
            Type::I64 | Type::Bool | Type::String => true,
            ty if is_list_type(ty) => is_supported_list_type(ty),
            ty if is_map_type(ty) => is_supported_map_type(ty),
            _ => false,
        }
}

fn option_payload_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega { head, args, .. } if head == "Option" && args.len() == 1 => args.first(),
        _ => None,
    }
}

fn result_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega { head, args, .. } if head == "Result" && args.len() == 2 => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

fn is_error_type(ty: &Type) -> bool {
    matches!(ty, Type::Resource(name) if name == "Error")
        || matches!(ty, Type::Vega { head, args, .. } if head == "Error" && args.is_empty())
}

fn result_payload_supported(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> bool {
    ty == &Type::Unit
        || matches!(ty, Type::I64 | Type::Bool | Type::String)
        || is_error_type(ty)
        || is_supported_map_type(ty)
        || is_supported_list_type(ty)
        || is_supported_option_type(ty)
        || is_supported_struct_type(ty, plans)
        || result_types(ty).is_some_and(|(ok, error)| {
            result_payload_supported(ok, plans) && result_payload_supported(error, plans)
        })
}

fn is_supported_result_type(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> bool {
    result_types(ty).is_some_and(|(ok, error)| {
        let Some(layout) = layout_type(ty) else {
            return false;
        };
        result_payload_supported(ok, plans)
            && result_payload_supported(error, plans)
            && matches!(
                drop_body_for_layout(&layout, plans),
                Some(crate::drop_glue::DropGlueBody::Result { .. })
            )
            && layout_words(&layout, plans).is_some()
    })
}

fn is_supported_option_type(ty: &Type) -> bool {
    option_payload_type(ty).is_some_and(|payload| {
        matches!(payload, Type::I64 | Type::Bool)
            || *payload == Type::String
            || is_supported_list_type(payload)
            || is_supported_map_type(payload)
    })
}

fn frame_width(
    ty: &Type,
    mode: Option<ParamMode>,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> usize {
    if ty == &Type::String {
        if mode == Some(ParamMode::Read) {
            2
        } else {
            STRING_WORDS
        }
    } else if is_supported_map_type(ty) {
        MAP_I64_WORDS
    } else if is_supported_list_type(ty) {
        LIST_I64_WORDS
    } else if let Some(payload) = option_payload_type(ty).filter(|_| is_supported_option_type(ty)) {
        1 + record_words(payload, plans).unwrap_or(1)
    } else if result_types(ty).is_some() {
        layout_type(ty)
            .and_then(|layout| layout_words(&layout, plans))
            .unwrap_or(1)
    } else if let Some(layout) = layout_type(ty) {
        layout_words(&layout, plans).unwrap_or(1)
    } else {
        1
    }
}

fn result_payload_words(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    if ty == &Type::Unit {
        return Some(0);
    }
    layout_words(&layout_type(ty)?, plans)
}

fn layout_type(ty: &Type) -> Option<LayoutType> {
    match ty {
        Type::Bool => Some(LayoutType::Bool),
        Type::I64 => Some(LayoutType::I64),
        Type::String => Some(LayoutType::String),
        Type::Unit => Some(LayoutType::Unit),
        Type::Resource(name) => Some(LayoutType::Named {
            name: name.clone(),
            args: Vec::new(),
        }),
        Type::Vega { head, args, .. } => Some(LayoutType::Named {
            name: head.clone(),
            args: args.iter().map(layout_type).collect::<Option<Vec<_>>>()?,
        }),
        _ => None,
    }
}

fn list_type_for(element: &Type) -> Type {
    Type::Vega {
        head: "List".into(),
        args: vec![element.clone()],
        ownership: crate::verified_ir::ValueOwnership::Owned,
    }
}

fn collect_runtime_types(
    ty: &Type,
    maps: &mut BTreeSet<Type>,
    lists: &mut BTreeSet<Type>,
    has_string: &mut bool,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) {
    if *ty == Type::String {
        *has_string = true;
        return;
    }
    if let Some(element) = list_element_type(ty) {
        if is_supported_list_type(ty) {
            lists.insert(ty.clone());
            collect_runtime_types(element, maps, lists, has_string, plans);
        }
        return;
    }
    if let Some((key, value)) = map_types(ty) {
        if is_supported_map_type(ty) {
            maps.insert(ty.clone());
            for element in [key, value] {
                let list_ty = list_type_for(element);
                if is_supported_list_type(&list_ty) {
                    lists.insert(list_ty);
                }
                collect_runtime_types(element, maps, lists, has_string, plans);
            }
        }
        return;
    }
    if let Some(payload) = option_payload_type(ty) {
        collect_runtime_types(payload, maps, lists, has_string, plans);
        return;
    }
    if is_nominal_struct_type(ty) {
        if let Some(fields) = struct_fields_for_type(ty, plans) {
            for field in fields {
                if let Some(field_ty) = type_from_layout(&field.ty) {
                    collect_runtime_types(&field_ty, maps, lists, has_string, plans);
                }
            }
        }
    }
}

