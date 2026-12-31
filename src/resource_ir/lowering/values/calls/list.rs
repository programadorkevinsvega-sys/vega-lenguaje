use super::super::super::LoweringState;
use super::MethodCall;
use crate::frontend_model::{ParamMode, Type};
use crate::resource_ir::{
    mutation_element_id, type_head, ListOperation, ListReadOperation, ListReadSignature,
    ResourceInstruction, ResourceInstructionKind,
};

pub(super) fn emit(
    state: &LoweringState<'_>,
    method: &MethodCall<'_>,
    output: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    if method.receiver_mode == Some(ParamMode::Read) && method.name == "clone" {
        output.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::ListClone {
                call: method.call,
                source: method.receiver,
                owner_slot: method.owner_slot,
            },
        });
        return Ok(());
    }
    match (method.receiver_mode, method.name) {
        (Some(ParamMode::Mut | ParamMode::Own), "push" | "append") => {
            let inserted_id = method.arguments.first().map(|_| {
                mutation_element_id(
                    method.receiver,
                    method.call,
                    crate::resource_ir::ElementRole::ListValue,
                )
            });
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::ListMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: ListOperation::Push,
                    arguments: method.arguments.to_vec(),
                    inserted_id,
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), "insert") => {
            let inserted_id = (method.arguments.len() >= 2).then_some(mutation_element_id(
                method.receiver,
                method.call,
                crate::resource_ir::ElementRole::ListValue,
            ));
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::ListMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: ListOperation::Insert,
                    arguments: method.arguments.to_vec(),
                    inserted_id,
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), "remove") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::ListMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: ListOperation::Remove,
                    arguments: method.arguments.to_vec(),
                    inserted_id: None,
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), "pop") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::ListMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: ListOperation::Pop,
                    arguments: method.arguments.to_vec(),
                    inserted_id: None,
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), "clear") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::ListMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: ListOperation::Clear,
                    arguments: method.arguments.to_vec(),
                    inserted_id: None,
                },
            });
        }
        (Some(ParamMode::Mut | ParamMode::Own), "truncate") => {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::ListMutate {
                    call: method.call,
                    container: method.receiver,
                    operation: ListOperation::Truncate,
                    arguments: method.arguments.to_vec(),
                    inserted_id: None,
                },
            });
        }
        (Some(ParamMode::Read), "get")
            if matches!(method.receiver_type, Type::Vega { head, args, .. }
                if head == "List" && args.as_slice() == [Type::I64]) =>
        {
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::ListRead {
                    call: method.call,
                    container: method.receiver,
                    operation: ListReadOperation::Get,
                    arguments: method.arguments.to_vec(),
                    signature: ListReadSignature {
                        container_type: method.receiver_type.clone(),
                        argument_types: method
                            .arguments
                            .iter()
                            .map(|argument| {
                                crate::resource_ir::expression(state.function, *argument)
                                    .map(|value| value.ty.clone())
                            })
                            .collect::<Result<_, _>>()?,
                        result_type: crate::resource_ir::expression(state.function, method.call)?
                            .ty
                            .clone(),
                    },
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
