use super::*;
use crate::resource_ir::ResourceInstructionKind;

pub(super) fn verify_container(
    context: &mut FunctionVerifier<'_, '_>,
    instruction: &ResourceInstruction,
) {
    let function = context.function;
    let local_count = context.local_count;
    let expression_types = &context.expression_types;
    let dynamic_ids = &mut context.dynamic_ids;
    let errors = &mut context.errors;
    match instruction {
        ResourceInstruction {
            kind: ResourceInstructionKind::ListInsert { container, id, .. },
            ..
        } => {
            if id.container != *container
                || id.role != ElementRole::ListValue
                || !dynamic_ids.insert(*id)
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "ID dinámico List inválido o duplicado".into(),
                });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::ListClone {
                    call,
                    source,
                    owner_slot,
                },
            ..
        } => {
            if call == source || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "ListClone contiene ValueId o slot inválido".into(),
                });
            }
            if let Err(message) =
                verify_container_owner(function, *call, *owner_slot, ContainerKind::List)
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message,
                });
            }
            if !function
                .owner_model
                .value_bindings
                .iter()
                .find(|binding| binding.value == *source)
                .is_some_and(|binding| {
                    type_head(&binding.ty) == Some("List") && resource_owner(&binding.ty)
                })
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "ListClone requiere una fuente List propietaria".into(),
                });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::MapClone {
                    call,
                    source,
                    owner_slot,
                },
            ..
        } => {
            if call == source || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "MapClone contiene ValueId o slot inválido".into(),
                });
            }
            if let Err(message) =
                verify_container_owner(function, *call, *owner_slot, ContainerKind::Map)
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message,
                });
            }
            if !function
                .owner_model
                .value_bindings
                .iter()
                .find(|binding| binding.value == *source)
                .is_some_and(|binding| {
                    type_head(&binding.ty) == Some("Map") && resource_owner(&binding.ty)
                })
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "MapClone requiere una fuente Map propietaria".into(),
                });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::MapInsert {
                    container,
                    key_id,
                    value_id,
                    ..
                },
            ..
        } => {
            if key_id.container != *container
                || value_id.container != *container
                || key_id.role != ElementRole::MapKey
                || value_id.role != ElementRole::MapValue
                || key_id.ordinal != value_id.ordinal
                || !dynamic_ids.insert(*key_id)
                || !dynamic_ids.insert(*value_id)
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "IDs dinámicos Map inválidos o duplicados".into(),
                });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::MapRead {
                    call,
                    container,
                    arguments,
                    ..
                },
            ..
        } => {
            let container_is_map = expression_types.get(container).is_some_and(|ty| {
                matches!(
                    ty,
                    Type::Vega {
                        head,
                        ownership: crate::frontend_model::ValueOwnership::Owned,
                        ..
                    } if head == "Map"
                )
            });
            if !expression_types.contains_key(call)
                || !expression_types.contains_key(container)
                || arguments
                    .iter()
                    .any(|argument| !expression_types.contains_key(argument))
                || !container_is_map
            {
                errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "MapRead referencia ValueId inexistente o un contenedor que no es Map propietario".into(),
                            });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::ListMutate {
                    container,
                    inserted_id,
                    ..
                },
            ..
        } => {
            if inserted_id.is_some_and(|id| {
                id.container != *container
                    || id.role != ElementRole::ListValue
                    || !dynamic_ids.insert(id)
            }) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "ID de inserción List inválido o duplicado".into(),
                });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::MapMutate {
                    container,
                    inserted_key_id,
                    inserted_value_id,
                    ..
                },
            ..
        } => match (inserted_key_id, inserted_value_id) {
            (Some(key), Some(value))
                if key.container == *container
                    && value.container == *container
                    && key.ordinal == value.ordinal
                    && key.role == ElementRole::MapKey
                    && value.role == ElementRole::MapValue
                    && dynamic_ids.insert(*key)
                    && dynamic_ids.insert(*value) => {}
            (None, None) => {}
            _ => errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "par de IDs dinámicos Map inválido".into(),
            }),
        },
        _ => {}
    }
}
