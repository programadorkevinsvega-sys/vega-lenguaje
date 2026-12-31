use super::super::ownership_pipeline_support::verified_resources;
use crate::owner_model::OwnerAction;
use crate::resource_ir::verify;

fn is_drop(action: &OwnerAction) -> bool {
    matches!(
        action,
        OwnerAction::Drop { .. } | OwnerAction::DropLocation { .. }
    )
}

#[test]
fn source_pipeline_models_exact_drop_and_rejects_duplicate_or_missing_drop() {
    let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    consume("owned" + "")
"#;
    let (_, resources) = verified_resources(source);
    let consume = resources
        .functions
        .iter()
        .position(|function| function.name == "consume")
        .expect("consume");
    let drop_count = resources.functions[consume]
        .owner_model
        .blocks
        .iter()
        .flat_map(|block| &block.actions)
        .filter(|action| is_drop(action))
        .count();
    assert_eq!(
        drop_count, 1,
        "el parámetro se destruye exactamente una vez"
    );

    let mut duplicate = resources.clone();
    let block = duplicate.functions[consume]
        .owner_model
        .blocks
        .iter_mut()
        .find(|block| block.actions.iter().any(is_drop))
        .expect("bloque con Drop");
    let index = block.actions.iter().position(is_drop).expect("Drop");
    let duplicate_drop = match block.actions[index].clone() {
        OwnerAction::Drop { place, .. } => OwnerAction::Drop {
            place,
            conditional: false,
        },
        OwnerAction::DropLocation { location, .. } => OwnerAction::DropLocation {
            location,
            conditional: false,
        },
        _ => unreachable!(),
    };
    block.actions.insert(index + 1, duplicate_drop);
    assert!(verify(&duplicate).is_err());

    let mut leaked = resources;
    let block = leaked.functions[consume]
        .owner_model
        .blocks
        .iter_mut()
        .find(|block| block.actions.iter().any(is_drop))
        .expect("bloque con Drop");
    let index = block.actions.iter().position(is_drop).expect("Drop");
    block.actions.remove(index);
    assert!(verify(&leaked).is_err());
}

#[test]
fn source_pipeline_requires_cleanup_on_early_return_paths() {
    let source = r#"
fn use_value(early: Bool, value: own String):
    if early:
        return
    print(value)
"#;
    let (_, resources) = verified_resources(source);
    let function = resources
        .functions
        .iter()
        .position(|function| function.name == "use_value")
        .expect("use_value");
    let return_block = resources.functions[function]
        .owner_model
        .blocks
        .iter()
        .position(|block| {
            matches!(
                block.terminator,
                crate::ownership_cfg::OwnershipTerminator::Return(None)
            )
        })
        .expect("retorno temprano");
    let block = &resources.functions[function].owner_model.blocks[return_block];
    assert!(block.actions.iter().any(is_drop));

    let mut missing_cleanup = resources;
    let block = &mut missing_cleanup.functions[function].owner_model.blocks[return_block];
    let index = block
        .actions
        .iter()
        .position(is_drop)
        .expect("Drop temprano");
    block.actions.remove(index);
    assert!(verify(&missing_cleanup).is_err());
}

#[test]
fn source_pipeline_preserves_transfers_between_functions() {
    let transfer = r#"
fn identity(value: own String) -> String:
    return value

fn consume(value: own String):
    print(value)

fn main():
    var original = "transfer"
    var moved = identity(original)
    consume(moved)
"#;
    let (_, resources) = verified_resources(transfer);
    assert!(resources.functions.iter().any(|function| {
        function
            .owner_model
            .blocks
            .iter()
            .flat_map(|block| &block.actions)
            .any(|action| matches!(action, OwnerAction::TransferCall { .. }))
    }));
    assert!(resources.functions.iter().any(|function| {
        function
            .owner_model
            .blocks
            .iter()
            .flat_map(|block| &block.actions)
            .any(|action| matches!(action, OwnerAction::Return { .. }))
    }));
    assert!(resources.functions.iter().any(|function| {
        function
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .any(|instruction| {
                matches!(
                    instruction.kind,
                    crate::resource_ir::ResourceInstructionKind::MoveOwner { .. }
                )
            })
    }));
}

#[test]
fn source_pipeline_preserves_partial_field_moves_and_reinitialization() {
    let partial =
        include_str!("../../../../tests/seguridad/positivos/movimiento_parcial_campos.lang");
    let (frontend, resources) = verified_resources(partial);
    assert!(frontend.functions.iter().any(|function| {
        function.ownership_cfg.blocks.iter().flat_map(|block| block.events())
            .any(|event| matches!(event, crate::ownership_cfg::OwnershipEvent::Move { place } if !place.projections.is_empty()))
    }));
    assert!(resources.functions.iter().any(|function| {
        function
            .owner_model
            .blocks
            .iter()
            .flat_map(|block| &block.actions)
            .any(|action| matches!(action, OwnerAction::StoreField { .. }))
    }));
}
