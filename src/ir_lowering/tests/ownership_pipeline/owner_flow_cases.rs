use super::super::ownership_pipeline_support::verified_resources;
use crate::owner_model::{OwnerAction, OwnerLocation};
use crate::ownership_cfg::{OwnershipTerminator, PlacePath};

#[test]
fn source_pipeline_verifies_owner_state_across_loop_backedges() {
    let source = r#"
fn main():
    var text = "loop owner"
    var index = 0
    while index < 2:
        print(text)
        index = index + 1
    print(text)
"#;
    let (frontend, mut resources) = verified_resources(source);
    let main = frontend
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main");
    let text_local = main
        .locals
        .iter()
        .find(|local| local.name == "text")
        .expect("local propietario que sobrevive al bucle")
        .id;
    assert!(main.ownership_cfg.blocks.iter().any(|block| {
        match block.terminator {
            OwnershipTerminator::Jump(target) => target <= block.id,
            OwnershipTerminator::Branch {
                then_block,
                else_block,
                ..
            } => then_block <= block.id || else_block <= block.id,
            _ => false,
        }
    }));
    let (header_block_id, backedge_block_id) = {
        let owner_main = resources
            .functions
            .iter()
            .find(|function| function.name == "main")
            .expect("OwnerModel de main");
        assert!(owner_main
            .owner_model
            .blocks
            .iter()
            .flat_map(|block| &block.actions)
            .any(|action| {
                matches!(action, OwnerAction::Drop { place, .. } if place.local == text_local)
            }));
        find_backedge(&owner_main.owner_model.blocks)
    };
    let owner_main = &mut resources
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("main en Resource SSA")
        .owner_model;
    owner_main.blocks[header_block_id as usize].actions.insert(
        0,
        OwnerAction::Read {
            place: PlacePath::root(text_local),
        },
    );
    owner_main.blocks[backedge_block_id as usize]
        .actions
        .push(OwnerAction::Move {
            place: PlacePath::root(text_local),
        });

    let models = resources
        .functions
        .iter()
        .map(|function| function.owner_model.clone())
        .collect::<Vec<_>>();
    let errors = crate::owner_model::verify_module(&models).expect_err(
        "el Move del cuerpo no puede reaparecer como propietario válido en la iteración siguiente",
    );
    assert!(
        errors.iter().any(|error| {
            error.message.contains("lectura de propietario")
                && error.message.contains("estado no válido")
        }),
        "{errors:?}"
    );
}

fn find_backedge(blocks: &[crate::owner_model::OwnerBlock]) -> (u32, u32) {
    blocks
        .iter()
        .find_map(|block| {
            cfg_successors(&block.terminator)
                .into_iter()
                .find(|target| *target <= block.id)
                .map(|target| (target, block.id))
        })
        .expect("CFG fuente contiene una arista de retorno")
}

fn cfg_successors(terminator: &OwnershipTerminator) -> Vec<u32> {
    match terminator {
        OwnershipTerminator::Jump(target) => vec![*target],
        OwnershipTerminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![*then_block, *else_block],
        OwnershipTerminator::Match {
            arms, otherwise, ..
        } => arms
            .iter()
            .map(|(_, target)| *target)
            .chain(std::iter::once(*otherwise))
            .collect(),
        OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
        OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
        OwnershipTerminator::Return(_)
        | OwnershipTerminator::Propagate { .. }
        | OwnershipTerminator::Unreachable => Vec::new(),
    }
}

#[test]
fn source_pipeline_derives_result_payload_identity_from_the_active_parent() {
    let source = include_str!("../../../../tests/seguridad/positivos/result_try_c_asm.lang");
    let (_, resources) = verified_resources(source);
    let relay = resources
        .functions
        .iter()
        .position(|function| function.name == "relay_bundle")
        .expect("relay_bundle");
    assert!(resources.functions[relay]
        .owner_model
        .blocks
        .iter()
        .flat_map(|block| &block.actions)
        .any(|action| matches!(action, OwnerAction::UnwrapTry { payload_type, .. } if payload_type.is_resource())));

    let mut missing_parent = resources;
    let action = missing_parent.functions[relay]
        .owner_model
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.actions)
        .find(|action| matches!(action, OwnerAction::UnwrapTry { .. }))
        .expect("UnwrapTry del payload propietario");
    let OwnerAction::UnwrapTry { source, .. } = action else {
        unreachable!()
    };
    *source = crate::owner_model::OwnerLocation::Local(crate::verified_ir::LocalId(u32::MAX));
    assert!(crate::resource_ir::verify(&missing_parent).is_err());
}

#[test]
fn owner_model_rejects_an_own_parameter_without_cleanup() {
    let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    consume("owned")
"#;
    let (frontend, resources) = verified_resources(source);
    let parameter = frontend
        .functions
        .iter()
        .find(|function| function.name == "consume")
        .expect("consume")
        .params[0]
        .local;
    let mut models = resources
        .functions
        .iter()
        .map(|function| function.owner_model.clone())
        .collect::<Vec<_>>();
    let consume = models
        .iter_mut()
        .find(|function| function.name == "consume")
        .expect("OwnerModel de consume");
    let root = PlacePath::root(parameter);
    let (block, action) = consume
        .blocks
        .iter_mut()
        .find_map(|block| {
            block
                .actions
                .iter()
                .position(|action| match action {
                    OwnerAction::Drop { place, .. } => place == &root,
                    OwnerAction::DropLocation { location, .. } => {
                        location == &OwnerLocation::Local(parameter)
                    }
                    _ => false,
                })
                .map(|action| (block, action))
        })
        .expect("Drop generado para el parámetro own");
    block.actions.remove(action);

    let errors = crate::owner_model::verify_module(&models)
        .expect_err("el parámetro own debe destruirse o transferirse en cada salida");
    assert!(
        errors.iter().any(|error| {
            error
                .message
                .contains("propietarios vivos sin Drop, transferencia o retorno")
        }),
        "{errors:?}"
    );
}
