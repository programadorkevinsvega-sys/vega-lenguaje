fn resource_instruction_error(
    resource: &ResourceSsaFunction,
    instruction: &ResourceInstruction,
    concrete_layouts: &[crate::resource_ir::ResourceTypeLayout],
) -> Option<String> {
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
    None
}
