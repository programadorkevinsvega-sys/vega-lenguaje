use super::super::super::LoweringState;
use super::MethodCall;
use crate::frontend_model::ParamMode;
use crate::resource_ir::{
    mutation_element_id, type_head, ElementRole, MapOperation, MapReadOperation,
    ResourceInstruction, ResourceInstructionKind,
};

pub(super) fn emit(
    _state: &LoweringState<'_>,
    method: &MethodCall<'_>,
    output: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    if method.receiver_mode == Some(ParamMode::Read) && method.name == "clone" {
        output.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::MapClone {
                call: method.call,
                source: method.receiver,
                owner_slot: method.owner_slot,
            },
        });
        return Ok(());
    }
    match (method.receiver_mode, method.name) {
        (Some(ParamMode::Mut | ParamMode::Own), "insert") => {
            let ids = (method.arguments.len() == 2).then_some((
                mutation_element_id(method.receiver, method.call, ElementRole::MapKey),
                mutation_element_id(method.receiver, method.call, ElementRole::MapValue),
            ));
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: MapOperation::Insert,
                    arguments: method.arguments.to_vec(),
                    inserted_key_id: ids.map(|pair| pair.0),
                    inserted_value_id: ids.map(|pair| pair.1),
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), "remove") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: MapOperation::Remove,
                    arguments: method.arguments.to_vec(),
                    inserted_key_id: None,
                    inserted_value_id: None,
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), "clear") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: MapOperation::Clear,
                    arguments: method.arguments.to_vec(),
                    inserted_key_id: None,
                    inserted_value_id: None,
                },
            });
        }
        (Some(ParamMode::Read), "get") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapRead {
                    call: method.call,
                    container: method.receiver,
                    operation: MapReadOperation::Get,
                    arguments: method.arguments.to_vec(),
                },
            });
        }
        (Some(ParamMode::Read), "contains_key") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapRead {
                    call: method.call,
                    container: method.receiver,
                    operation: MapReadOperation::ContainsKey,
                    arguments: method.arguments.to_vec(),
                },
            });
        }
        (Some(ParamMode::Read), "keys") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapRead {
                    call: method.call,
                    container: method.receiver,
                    operation: MapReadOperation::Keys,
                    arguments: method.arguments.to_vec(),
                },
            });
        }
        (Some(ParamMode::Read), "values") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapRead {
                    call: method.call,
                    container: method.receiver,
                    operation: MapReadOperation::Values,
                    arguments: method.arguments.to_vec(),
                },
            });
        }
        (Some(ParamMode::Read), "len") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapRead {
                    call: method.call,
                    container: method.receiver,
                    operation: MapReadOperation::Len,
                    arguments: method.arguments.to_vec(),
                },
            });
        }
        (Some(ParamMode::Read), "is_empty") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::MapRead {
                    call: method.call,
                    container: method.receiver,
                    operation: MapReadOperation::IsEmpty,
                    arguments: method.arguments.to_vec(),
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), _) => {
            return Err(format!(
                "mutación de contenedor no modelada: {}.{}",
                type_head(method.receiver_type).unwrap_or("container"),
                method.name
            ));
        }
        _ => {}
    }
    Ok(())
}
