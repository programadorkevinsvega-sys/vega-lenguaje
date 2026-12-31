use super::LoweringState;
use crate::frontend_model::{FrontendExpressionKind, Type};
use crate::ownership_cfg::{
    OwnershipBlock, OwnershipEvent, OwnershipInstruction, OwnershipOperation, OwnershipTerminator,
};
use crate::resource_ir::{
    expression, mutation_element_id, resource_owner, ElementRole, ResourceBlock,
    ResourceInstruction, ResourceInstructionKind,
};

pub(super) fn lower_block(
    block: &OwnershipBlock,
    state: &mut LoweringState<'_>,
) -> Result<ResourceBlock, String> {
    let mut instructions = Vec::new();
    for (instruction_index, instruction) in block.instructions.iter().enumerate() {
        match instruction {
            OwnershipInstruction::Event(event) => {
                lower_event(block, instruction_index, event, state, &mut instructions)?;
            }
            OwnershipInstruction::Operation(operation) => {
                lower_operation(operation, state, &mut instructions)?;
            }
        }
    }
    lower_terminator(&block.terminator, state, &mut instructions)?;
    Ok(ResourceBlock {
        id: block.id,
        instructions,
        terminator: block.terminator.clone(),
    })
}

fn lower_event(
    block: &OwnershipBlock,
    instruction_index: usize,
    event: &OwnershipEvent,
    state: &mut LoweringState<'_>,
    instructions: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    match event {
        OwnershipEvent::Init { place } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::InitializeOwner {
                place: place.clone(),
            },
        }),
        OwnershipEvent::Read { place } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::ReadOwner {
                place: place.clone(),
            },
        }),
        OwnershipEvent::Move { place } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::MoveOwner {
                place: place.clone(),
            },
        }),
        OwnershipEvent::BorrowShared { origin, .. } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::BorrowOwner {
                place: origin.clone(),
                mutable: false,
            },
        }),
        OwnershipEvent::BorrowMut { origin, .. } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::BorrowOwner {
                place: origin.clone(),
                mutable: true,
            },
        }),
        OwnershipEvent::EndBorrow { loan } | OwnershipEvent::EndBorrowIfActive { loan } => {
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::EndResourceBorrow { loan: *loan },
            })
        }
        OwnershipEvent::Drop { place, ty } => {
            if ty == &Type::String {
                let next_operation =
                    block.instructions[instruction_index + 1..]
                        .iter()
                        .find_map(|instruction| match instruction {
                            OwnershipInstruction::Operation(operation) => Some(operation),
                            OwnershipInstruction::Event(_) => None,
                        });
                if let Some(OwnershipOperation::AssignLocal { local, value }) = next_operation {
                    if local == &place.local {
                        state.emit_value(*value, instructions)?;
                        instructions.push(ResourceInstruction {
                            result: None,
                            kind: ResourceInstructionKind::Evaluate(*value),
                        });
                    }
                }
            }
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::DropOwner {
                    place: place.clone(),
                    ty: ty.clone(),
                    conditional: true,
                },
            })
        }
        OwnershipEvent::AssumeVariant { place, variant } => {
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::AssumeVariant {
                    place: place.clone(),
                    variant: variant.clone(),
                },
            })
        }
    }
    Ok(())
}

fn lower_operation(
    operation: &OwnershipOperation,
    state: &mut LoweringState<'_>,
    instructions: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    let function = state.function;
    match operation {
        OwnershipOperation::Declare { local, value } => {
            state.emit_value(*value, instructions)?;
            let local_ty = &function
                .locals
                .get(local.0 as usize)
                .ok_or_else(|| format!("LocalId {} inexistente en Declare", local.0))?
                .ty;
            let value_ty = &expression(function, *value)?.ty;
            if resource_owner(local_ty) || resource_owner(value_ty) {
                instructions.push(ResourceInstruction {
                    result: None,
                    kind: ResourceInstructionKind::AssignOwner {
                        local: *local,
                        value: *value,
                        replaces_owner: false,
                    },
                });
            } else {
                if local_ty != value_ty {
                    return Err(format!(
                        "Declare de LocalId {} tiene tipos incompatibles: {:?} <- {:?}",
                        local.0, local_ty, value_ty
                    ));
                }
                instructions.push(ResourceInstruction {
                    result: None,
                    kind: ResourceInstructionKind::AssignLocal {
                        local: *local,
                        value: *value,
                    },
                });
            }
        }
        OwnershipOperation::AssignLocal { local, value } => {
            state.emit_value(*value, instructions)?;
            let local_ty = &function
                .locals
                .get(local.0 as usize)
                .ok_or_else(|| format!("LocalId {} inexistente en AssignLocal", local.0))?
                .ty;
            let value_ty = &expression(function, *value)?.ty;
            if resource_owner(local_ty) || resource_owner(value_ty) {
                instructions.push(ResourceInstruction {
                    result: None,
                    kind: ResourceInstructionKind::AssignOwner {
                        local: *local,
                        value: *value,
                        replaces_owner: true,
                    },
                });
            } else {
                if local_ty != value_ty {
                    return Err(format!(
                        "AssignLocal de LocalId {} tiene tipos incompatibles: {:?} <- {:?}",
                        local.0, local_ty, value_ty
                    ));
                }
                instructions.push(ResourceInstruction {
                    result: None,
                    kind: ResourceInstructionKind::AssignLocal {
                        local: *local,
                        value: *value,
                    },
                });
            }
        }
        OwnershipOperation::BindPattern { source, local } => {
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::BindPattern {
                    source: source.clone(),
                    local: *local,
                },
            });
        }
        OwnershipOperation::AssignPlace { target, value } => {
            let target_expression = expression(function, *target)?;
            if let FrontendExpressionKind::Index { base, index } = &target_expression.kind {
                let base_expression = expression(function, *base)?;
                if let Type::Vega { head, args, .. } = &base_expression.ty {
                    if head == "Map" && args.len() == 2 {
                        let key_expression = expression(function, *index)?;
                        let value_expression = expression(function, *value)?;
                        if key_expression.ty != args[0] || value_expression.ty != args[1] {
                            return Err(format!(
                                            "asignación Map indexada incompatible en ValueId {}: clave {:?}, valor {:?}, esperado {:?}/{:?}",
                                            target.0, key_expression.ty, value_expression.ty, args[0], args[1]
                                        ));
                        }
                        state.emit_value(*target, instructions)?;
                        state.emit_value(*value, instructions)?;
                        instructions.push(ResourceInstruction {
                            result: None,
                            kind: ResourceInstructionKind::MapInsert {
                                container: *base,
                                key: *index,
                                value: *value,
                                key_id: mutation_element_id(*base, *target, ElementRole::MapKey),
                                value_id: mutation_element_id(
                                    *base,
                                    *target,
                                    ElementRole::MapValue,
                                ),
                            },
                        });
                        return Ok(());
                    }
                }
            }
            state.emit_value(*target, instructions)?;
            state.emit_value(*value, instructions)?;
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::AssignPlace {
                    target: *target,
                    value: *value,
                },
            });
        }
        OwnershipOperation::Invoke { call } => {
            state.emit_value(*call, instructions)?;
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::Invoke { call: *call },
            });
        }
        OwnershipOperation::Evaluate(value) => {
            state.emit_value(*value, instructions)?;
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::Evaluate(*value),
            });
        }
    }
    Ok(())
}

fn lower_terminator(
    terminator: &OwnershipTerminator,
    state: &mut LoweringState<'_>,
    instructions: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    let function = state.function;
    match terminator {
        crate::ownership_cfg::OwnershipTerminator::Branch { condition, .. } => {
            state.emit_value(*condition, instructions)?;
        }
        crate::ownership_cfg::OwnershipTerminator::Match { scrutinee, .. } => {
            state.emit_value(*scrutinee, instructions)?;
        }
        crate::ownership_cfg::OwnershipTerminator::ForNext { iterable, .. } => {
            state.emit_value(*iterable, instructions)?;
        }
        crate::ownership_cfg::OwnershipTerminator::Try { operand, .. }
        | crate::ownership_cfg::OwnershipTerminator::Propagate { operand, .. } => {
            state.emit_value(*operand, instructions)?;
        }
        crate::ownership_cfg::OwnershipTerminator::Return(Some(value))
            if expression(function, *value)?.ty.is_resource() =>
        {
            state.emit_value(*value, instructions)?;
        }
        _ => {}
    }
    Ok(())
}
