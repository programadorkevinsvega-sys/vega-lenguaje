use super::*;
use crate::owner_model::OwnerAction;
use crate::resource_ir::ResourceInstructionKind;

const MOVE_SOURCE: &str =
    "fn main():\n    original = \"owned\"\n    moved = original\n    print(moved)\n";

#[test]
fn relation_rejects_a_move_rewritten_as_a_read() {
    let backend = backend_for(MOVE_SOURCE);
    let mut low_level = backend.resource_low_level().clone();
    let instruction = low_level.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find(|instruction| matches!(instruction.kind, ResourceInstructionKind::MoveOwner { .. }))
        .expect("movimiento de owner");
    let ResourceInstructionKind::MoveOwner { place } = &instruction.kind else {
        unreachable!()
    };
    instruction.kind = ResourceInstructionKind::ReadOwner {
        place: place.clone(),
    };

    rejects_low_level_change(&backend, &low_level, "movimiento de propiedad");
}

#[test]
fn relation_rejects_an_omitted_owner_transfer() {
    let backend = backend_for(MOVE_SOURCE);
    let mut low_level = backend.resource_low_level().clone();
    let block = low_level.functions[0]
        .blocks
        .iter_mut()
        .find(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(
                    instruction.kind,
                    ResourceInstructionKind::AssignOwner { .. }
                )
            })
        })
        .expect("asignación propietaria");
    let index = block
        .instructions
        .iter()
        .position(|instruction| {
            matches!(
                instruction.kind,
                ResourceInstructionKind::AssignOwner { .. }
            )
        })
        .expect("índice de transferencia");
    block.instructions.remove(index);

    rejects_low_level_change(&backend, &low_level, "transferencia de propiedad");
}

#[test]
fn relation_rejects_omitted_and_duplicated_drops() {
    let backend = backend_for("fn main():\n    owned = \"released\"\n");
    let mut missing_drop = backend.resource_low_level().clone();
    let block = missing_drop.functions[0]
        .blocks
        .iter_mut()
        .find(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(instruction.kind, ResourceInstructionKind::DropOwner { .. })
            })
        })
        .expect("bloque con Drop");
    let index = block
        .instructions
        .iter()
        .position(|instruction| {
            matches!(instruction.kind, ResourceInstructionKind::DropOwner { .. })
        })
        .expect("índice Drop");
    block.instructions.remove(index);
    rejects_low_level_change(&backend, &missing_drop, "Drop/liberación");

    let mut duplicate_drop = backend.resource_low_level().clone();
    let block = duplicate_drop.functions[0]
        .blocks
        .iter_mut()
        .find(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(instruction.kind, ResourceInstructionKind::DropOwner { .. })
            })
        })
        .expect("bloque con Drop");
    let drop = block
        .instructions
        .iter()
        .find(|instruction| matches!(instruction.kind, ResourceInstructionKind::DropOwner { .. }))
        .expect("Drop original")
        .clone();
    block.instructions.push(drop);
    rejects_low_level_change(&backend, &duplicate_drop, "Drop/liberación");
}

#[test]
fn relation_rejects_an_allocation_identity_or_capacity_change() {
    let backend = backend_for("fn main():\n    value = \"allocated\"\n    print(value)\n");
    let mut low_level = backend.resource_low_level().clone();
    let allocation = low_level.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find(|instruction| {
            matches!(
                instruction.kind,
                ResourceInstructionKind::AllocateString { .. }
            )
        })
        .expect("asignación String");
    let ResourceInstructionKind::AllocateString { capacity, .. } = &mut allocation.kind else {
        unreachable!()
    };
    *capacity += 1;

    rejects_low_level_change(&backend, &low_level, "asignación e identidad de memoria");
}

#[test]
fn relation_rejects_owner_model_that_omits_a_drop_action() {
    let backend = backend_for("fn main():\n    owned = \"released\"\n");
    let mut low_level = backend.resource_low_level().clone();
    let actions = &mut low_level.functions[0].owner_model.blocks[0].actions;
    let index = actions
        .iter()
        .position(|action| matches!(action, OwnerAction::Drop { .. }))
        .expect("acción Drop del OwnerModel");
    actions.remove(index);

    rejects_low_level_change(&backend, &low_level, "OwnerModel");
}
