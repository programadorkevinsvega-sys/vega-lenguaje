use super::super::LoweringState;
use crate::frontend_model::Type;
use crate::ownership_cfg::{
    OwnershipBlock, OwnershipEvent, OwnershipInstruction, OwnershipOperation,
};
use crate::resource_ir::{ResourceInstruction, ResourceInstructionKind};

pub(super) fn lower_event(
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
        OwnershipEvent::BorrowShared {
            loan,
            origin,
            holder,
        } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::BorrowOwner {
                place: origin.clone(),
                loan: *loan,
                holder: *holder,
                mutable: false,
            },
        }),
        OwnershipEvent::BorrowMut {
            loan,
            origin,
            holder,
        } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::BorrowOwner {
                place: origin.clone(),
                loan: *loan,
                holder: *holder,
                mutable: true,
            },
        }),
        OwnershipEvent::EndBorrow { loan } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::EndResourceBorrow {
                loan: *loan,
                conditional: false,
            },
        }),
        OwnershipEvent::EndBorrowIfActive { loan } => instructions.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::EndResourceBorrow {
                loan: *loan,
                conditional: true,
            },
        }),
        OwnershipEvent::Drop { place, ty } => {
            emit_replacement_value(block, instruction_index, place, ty, state, instructions)?;
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::DropOwner {
                    place: place.clone(),
                    ty: ty.clone(),
                    conditional: true,
                },
            });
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

fn emit_replacement_value(
    block: &OwnershipBlock,
    instruction_index: usize,
    place: &crate::ownership_cfg::PlacePath,
    ty: &Type,
    state: &mut LoweringState<'_>,
    instructions: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    if ty != &Type::String {
        return Ok(());
    }
    let next_operation = block.instructions[instruction_index + 1..].iter().find_map(
        |instruction| match instruction {
            OwnershipInstruction::Operation(operation) => Some(operation),
            OwnershipInstruction::Event(_) => None,
        },
    );
    if let Some(OwnershipOperation::AssignLocal { local, value }) = next_operation {
        if local == &place.local {
            state.emit_value(*value, instructions)?;
            instructions.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::Evaluate(*value),
            });
        }
    }
    Ok(())
}
