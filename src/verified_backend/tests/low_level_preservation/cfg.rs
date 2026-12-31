use super::*;
use crate::ownership_cfg::OwnershipTerminator;

#[test]
fn relation_rejects_a_lost_branch() {
    let backend =
        backend_for("fn main():\n    if true:\n        print(1)\n    else:\n        print(2)\n");
    let mut low_level = backend.resource_low_level().clone();
    let branch = low_level.functions[0]
        .blocks
        .iter_mut()
        .find(|block| matches!(block.terminator, OwnershipTerminator::Branch { .. }))
        .expect("terminador Branch");
    branch.terminator = OwnershipTerminator::Unreachable;

    rejects_low_level_change(&backend, &low_level, "rama");
}

#[test]
fn relation_rejects_a_changed_return_value() {
    let backend = backend_for(
        "fn identity(value: Int) -> Int:\n    return value\n\nfn main():\n    print(identity(1))\n",
    );
    let mut low_level = backend.resource_low_level().clone();
    let returned = low_level
        .functions
        .iter_mut()
        .find(|function| function.name == "identity")
        .expect("función identity")
        .blocks
        .iter_mut()
        .find(|block| matches!(block.terminator, OwnershipTerminator::Return(Some(_))))
        .expect("retorno con ValueId");
    returned.terminator = OwnershipTerminator::Return(None);

    rejects_low_level_change(&backend, &low_level, "retorno");
}

#[test]
fn relation_rejects_changed_result_propagation_and_cleanup_route() {
    let backend = backend_for(
        "fn convert(text: String) -> Result[Int, Error]:\n    value = text.to_int()?\n    return Ok(value)\n\nfn main():\n    print(1)\n",
    );
    let mut low_level = backend.resource_low_level().clone();
    let propagation = low_level
        .functions
        .iter_mut()
        .flat_map(|function| &mut function.blocks)
        .find(|block| matches!(block.terminator, OwnershipTerminator::Propagate { .. }))
        .expect("terminador Propagate");
    propagation.terminator = OwnershipTerminator::Return(None);

    rejects_low_level_change(&backend, &low_level, "propagación Result/Option");
}

#[test]
fn relation_accepts_block_reordering_when_cfg_ids_are_preserved() {
    let backend =
        backend_for("fn main():\n    if true:\n        print(1)\n    else:\n        print(2)\n");
    let mut low_level = backend.resource_low_level().clone();
    let blocks = &mut low_level.functions[0].blocks;
    assert!(blocks.len() > 1, "fixture requiere varios bloques");
    blocks.reverse();

    crate::verified_backend::verify_resource_bundle(backend.resources(), &low_level)
        .expect("la relación CFG usa BlockId y conserva todos los destinos");
}
