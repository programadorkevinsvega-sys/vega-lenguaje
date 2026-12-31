use super::*;
use crate::resource_ir::ResourceInstructionKind;

pub(super) fn verify_typed(
    context: &mut FunctionVerifier<'_, '_>,
    instruction: &ResourceInstruction,
) {
    let module = context.module;
    let function = context.function;
    let local_count = context.local_count;
    let expression_types = &context.expression_types;
    let allocation_ids = &mut context.allocation_ids;
    let value_ids = &mut context.value_ids;
    let errors = &mut context.errors;
    match instruction {
        ResourceInstruction {
            kind:
                ResourceInstructionKind::ListRead {
                    call,
                    container,
                    operation,
                    arguments,
                    signature,
                },
            ..
        } => {
            let signature_matches = expression_types
                .get(container)
                .is_some_and(|ty| *ty == &signature.container_type)
                && expression_types
                    .get(call)
                    .is_some_and(|ty| *ty == &signature.result_type)
                && arguments.len() == signature.argument_types.len()
                && arguments
                    .iter()
                    .zip(&signature.argument_types)
                    .all(|(argument, ty)| {
                        expression_types
                            .get(argument)
                            .is_some_and(|actual| *actual == ty)
                    });
            let operation_matches = matches!(operation, ListReadOperation::Get)
                && matches!(&signature.container_type, Type::Vega { head, args, .. }
                                if head == "List" && args.as_slice() == [Type::I64])
                && signature.argument_types.as_slice() == [Type::I64]
                && matches!(&signature.result_type, Type::Vega { head, args, .. }
                                if head == "Option" && args.as_slice() == [Type::I64]);
            if !signature_matches || !operation_matches {
                errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: format!(
                                    "ListRead {:?} no conserva tipos de argumentos/receptor/retorno verificados",
                                    operation
                                ),
                            });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::Allocate {
                    allocation,
                    value,
                    owner_slot,
                    kind,
                    ..
                },
            ..
        } => {
            if !allocation_ids.insert(*allocation) || !value_ids.insert(*value) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "allocation o ValueId duplicado".into(),
                });
            }
            if owner_slot.is_some_and(|slot| slot.0 as usize >= local_count) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "slot propietario inexistente".into(),
                });
            }
            if let Err(message) = verify_container_owner(function, *value, *owner_slot, *kind) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message,
                });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::ConstructResult {
                    value,
                    variant,
                    payload,
                    owner_slot,
                },
            ..
        } => {
            if !value_ids.insert(*value)
                || value == payload
                || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count)
                || !matches!(variant.as_str(), "Ok" | "Err")
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "ConstructResult contiene discriminante, ValueId o slot inválido"
                        .into(),
                });
            }
            let binding = function
                .owner_model
                .value_bindings
                .iter()
                .find(|binding| binding.value == *value);
            if !binding.is_some_and(|binding| {
                matches!(
                    &binding.ty,
                    Type::Vega {
                        head,
                        ownership: crate::frontend_model::ValueOwnership::Owned,
                        args,
                    } if head == "Result" && args.len() == 2
                ) && binding.owner.is_some()
            }) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: format!(
                        "ConstructResult {} no conserva el OwnerId tipado de ValueId {}",
                        variant, value.0
                    ),
                });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::ConstructStruct {
                    value,
                    name,
                    arguments,
                    owner_slot,
                },
            ..
        } => {
            if !value_ids.insert(*value)
                || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count)
                || arguments
                    .iter()
                    .any(|argument| argument == value || !expression_types.contains_key(argument))
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "ConstructStruct contiene ValueId o slot inválido".into(),
                });
            }
            let binding = function
                .owner_model
                .value_bindings
                .iter()
                .find(|binding| binding.value == *value);
            if !binding.is_some_and(|binding| {
                matches!(
                    &binding.ty,
                    Type::Vega {
                        head,
                        ownership: crate::frontend_model::ValueOwnership::Owned,
                        ..
                    } if head == name
                ) && binding.owner.is_some()
            }) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: format!(
                        "ConstructStruct '{}' no conserva el OwnerId tipado de ValueId {}",
                        name, value.0
                    ),
                });
            }
            let layout = module
                .metadata
                .layouts
                .iter()
                .find(|layout| layout.name == *name);
            let fields_match = layout
                .and_then(|layout| {
                    binding.and_then(|binding| concrete_struct_field_types(layout, &binding.ty))
                })
                .is_some_and(|fields| {
                    fields.len() == arguments.len()
                        && fields.iter().zip(arguments).all(|(field, argument)| {
                            expression_types
                                .get(argument)
                                .and_then(|ty| {
                                    crate::layout_contracts::layout_type_from_ir_type(ty).ok()
                                })
                                .is_some_and(|actual| actual == *field)
                        })
                });
            if !fields_match {
                errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: format!(
                                    "ConstructStruct '{}' no coincide con el layout concreto y los tipos de sus campos",
                                    name
                                ),
                            });
            }
        }
        ResourceInstruction {
            kind:
                ResourceInstructionKind::AllocateString {
                    allocation,
                    value,
                    owner_slot,
                    owner,
                    bytes,
                    byte_len,
                    capacity,
                },
            ..
        } => {
            if !allocation_ids.insert(*allocation) || !value_ids.insert(*value) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "allocation o ValueId duplicado".into(),
                });
            }
            if usize::try_from(*byte_len).ok() != Some(bytes.len())
                || usize::try_from(*capacity)
                    .ok()
                    .is_none_or(|capacity| capacity < bytes.len())
                || std::str::from_utf8(bytes).is_err()
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message:
                        "payload String no conserva una secuencia UTF-8 válida con longitud exacta"
                            .into(),
                });
            }
            if owner_slot.is_some_and(|slot| slot.0 as usize >= local_count) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "slot String inexistente".into(),
                });
            }
            if let Err(message) = verify_string_owner(function, *value, *owner_slot) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message,
                });
            }
            if function
                .owner_model
                .value_bindings
                .iter()
                .find(|binding| binding.value == *value)
                .and_then(|binding| binding.owner)
                != Some(*owner)
            {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: format!(
                        "String ValueId {} no conserva el OwnerId asociado a su asignación",
                        value.0
                    ),
                });
            }
        }
        _ => {}
    }
}
