use super::instruction_support_collections::{
    list_clone_supported, list_insert_supported, list_mutate_supported, list_read_supported,
    map_clone_supported, map_insert_supported, map_mutate_supported, map_read_supported,
};
use super::instruction_support_patterns::{assign_place_supported, bind_pattern_supported};
use super::{
    is_supported_list, is_supported_map, resource_value_by_id, ResourceInstruction,
    ResourceInstructionKind, ResourceSsaFunction,
};

pub(super) fn resource_instruction_error(
    resource: &ResourceSsaFunction,
    instruction: &ResourceInstruction,
    concrete_layouts: &[crate::resource_ir::ResourceTypeLayout],
) -> Option<String> {
    let supported =
        match instruction {
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::Allocate {
                        value,
                        kind: crate::resource_ir::ContainerKind::List,
                        ..
                    },
                ..
            } => resource_value_by_id(resource, *value)
                .is_some_and(|value| is_supported_list(&value.ty)),
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::Allocate {
                        value,
                        kind: crate::resource_ir::ContainerKind::Map,
                        ..
                    },
                ..
            } => resource_value_by_id(resource, *value)
                .is_some_and(|value| is_supported_map(&value.ty)),
            ResourceInstruction {
                kind: ResourceInstructionKind::ConstructStruct { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ConstructResult { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::AllocateString { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::InitializeOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ReadOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::MoveOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::BorrowOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::EndResourceBorrow { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::DropOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::AssumeVariant { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::AssignOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::AssignLocal { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::Invoke { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::Evaluate(_),
                ..
            } => true,
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListInsert {
                        container,
                        element,
                        id,
                    },
                ..
            } => list_insert_supported(resource, container, element, id),
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListClone {
                        call, source: base, ..
                    },
                ..
            } => list_clone_supported(resource, call, base),
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::MapClone {
                        call, source: base, ..
                    },
                ..
            } => map_clone_supported(resource, call, base),
            ResourceInstruction {
                kind: ResourceInstructionKind::ListMutate { operation, .. },
                ..
            } => list_mutate_supported(operation),
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::MapInsert {
                        container,
                        key,
                        value,
                        key_id,
                        value_id,
                    },
                ..
            } => map_insert_supported(resource, container, key, value, key_id, value_id),
            ResourceInstruction {
                kind: ResourceInstructionKind::MapRead { call, .. },
                ..
            } => map_read_supported(resource, call),
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListRead {
                        call,
                        container,
                        operation,
                        arguments,
                        ..
                    },
                ..
            } => match list_read_supported(resource, call, container, operation, arguments) {
                Ok(supported) => supported,
                Err(message) => return Some(message),
            },
            ResourceInstruction {
                kind: ResourceInstructionKind::MapMutate { call, .. },
                ..
            } => map_mutate_supported(resource, call),
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::BindPattern {
                        source: place,
                        local,
                    },
                ..
            } => bind_pattern_supported(resource, concrete_layouts, place, local),
            ResourceInstruction {
                kind: ResourceInstructionKind::AssignPlace { target, value },
                ..
            } => assign_place_supported(resource, target, value),
        };
    if !supported {
        return Some(format!(
            "instrucción {:?} sin lowering C Resource SSA para '{}'",
            instruction, resource.name
        ));
    }
    None
}
