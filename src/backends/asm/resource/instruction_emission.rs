use super::imports::{
    BTreeSet, LocalId, OwnershipTerminator, ResourceInstruction, ResourceInstructionKind,
};
use super::FunctionEmitter;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
        block: u32,
        instruction_index: usize,
    ) -> Result<(), String> {
        match instruction {
            ResourceInstruction {
                kind: ResourceInstructionKind::AllocateString { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::Allocate { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ConstructStruct { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ConstructResult { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::MapInsert { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::MapRead { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ListRead { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ListClone { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::MapClone { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::MapMutate { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ListMutate { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ListInsert { .. },
                ..
            } => self.emit_allocation_collection_instruction(instruction, pending_moves)?,
            ResourceInstruction {
                kind: ResourceInstructionKind::MoveOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::DropOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::AssignOwner { .. },
                ..
            } => self.emit_owner_instruction(
                instruction,
                terminator,
                pending_moves,
                block,
                instruction_index,
            )?,
            ResourceInstruction {
                kind: ResourceInstructionKind::AssignLocal { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::AssignPlace { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::AssumeVariant { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::BindPattern { .. },
                ..
            } => self.emit_assignment_instruction(instruction, pending_moves)?,
            ResourceInstruction {
                kind: ResourceInstructionKind::Invoke { call },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::Evaluate(call),
                ..
            } => {
                self.emit_expression(*call, pending_moves)?;
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::InitializeOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::ReadOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::BorrowOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::EndResourceBorrow { .. },
                ..
            } => {}
        }
        Ok(())
    }
}
