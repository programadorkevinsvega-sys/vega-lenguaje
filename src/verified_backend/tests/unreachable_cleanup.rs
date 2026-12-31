use super::*;
use crate::drop_glue::{
    execute_verified_drop_path, ContainerKind, DropPathExit, DropPathSlots, DropRuntime, DropValue,
    RuntimeAllocation,
};
use crate::owner_model::{OwnerAction, OwnerLocation};
use crate::ownership_cfg::{OwnershipEvent, OwnershipInstruction, OwnershipTerminator, PlacePath};
use crate::verified_ir::{FrontendFunction, LocalId, Type};
use std::collections::{BTreeSet, VecDeque};

const SOURCE: &str = "fn main():\n    owned = \"must be dropped\"\n    value: Option[Int] = None\n    match value:\n        Some(number) -> print(number)\n        None -> print(0)\n";

#[derive(Default)]
struct StringDropRuntime {
    dropped: Vec<String>,
}

impl DropRuntime for StringDropRuntime {
    fn drop_string(&mut self, value: String) {
        self.dropped.push(value);
    }

    fn drop_external(&mut self, _symbol: &str, _handle: u64) {
        panic!("no se esperaba un destructor externo");
    }

    fn drop_rust_native(&mut self, _type_path: &str, _handle: u64) {
        panic!("no se esperaba un destructor Rust");
    }

    fn drop_builtin_handle(&mut self, _name: &str, _handle: u64) {
        panic!("no se esperaba un handle builtin");
    }

    fn release_container(&mut self, _kind: ContainerKind, _elements: usize) {
        panic!("no se esperaba una colección");
    }

    fn release_allocation(&mut self, _allocation: RuntimeAllocation) -> Result<(), String> {
        panic!("no se esperaba una asignación física");
    }
}

fn path_to_unreachable_drop(function: &FrontendFunction, local: LocalId) -> Vec<u32> {
    let cfg = &function.ownership_cfg;
    let mut queue = VecDeque::from([vec![cfg.entry]]);
    let mut visited = BTreeSet::new();
    while let Some(path) = queue.pop_front() {
        let block_id = *path.last().expect("ruta no vacía");
        let block = &cfg.blocks[block_id as usize];
        if matches!(block.terminator, OwnershipTerminator::Unreachable)
            && block.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place,
                        ty: Type::String,
                    }) if place.local == local && place.projections.is_empty()
                )
            })
        {
            return path;
        }
        if !visited.insert(block_id) {
            continue;
        }
        let successors = match &block.terminator {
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
        };
        for successor in successors {
            if !visited.contains(&successor) {
                let mut next = path.clone();
                next.push(successor);
                queue.push_back(next);
            }
        }
    }
    panic!("no existe una ruta Unreachable con Drop para {local:?}");
}

#[test]
fn source_pipeline_executes_verified_drop_before_unreachable_exactly_once() {
    let lowered = lower_source(SOURCE);
    let frontend = lowered.clone();
    let backend = verified_backend(lowered);
    let function = frontend
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main en frontend");
    let local = function
        .locals
        .iter()
        .find(|local| local.name == "owned")
        .expect("local propietario fuente");
    let path = path_to_unreachable_drop(function, local.id);
    let exit_block = &function.ownership_cfg.blocks[*path.last().unwrap() as usize];
    let owner_model = &backend.resources().functions[0].owner_model;
    assert!(owner_model.blocks[exit_block.id as usize]
        .actions
        .iter()
        .any(|action| matches!(action, OwnerAction::Drop { place, .. } if place == &PlacePath::root(local.id))));
    assert!(owner_model.definitions.iter().any(|definition| {
        definition.location == OwnerLocation::Local(local.id) && definition.ty == Type::String
    }));

    let mut slots: DropPathSlots = function
        .locals
        .iter()
        .map(|local| (local.id, None))
        .collect();
    let literal = function
        .locals
        .iter()
        .find(|candidate| candidate.name.starts_with("$tmp") && candidate.ty == Type::String)
        .expect("temporal propietario para el literal");
    slots.insert(
        literal.id,
        Some(DropValue::String("must be dropped".into())),
    );
    let mut runtime = StringDropRuntime::default();
    let result = execute_verified_drop_path(
        function,
        &path,
        &mut slots,
        backend.drop_plans(),
        &mut runtime,
    )
    .unwrap_or_else(|error| {
        panic!(
            "la ruta del CFG verificado ejecuta su plan Drop: {error}; locals={:?}; slots={slots:?}",
            function.locals
        )
    });

    assert_eq!(result.exit, DropPathExit::Unreachable);
    assert!(result.transfers.is_empty());
    assert_eq!(runtime.dropped, ["must be dropped"]);
    assert!(slots.values().all(Option::is_none));
}

#[test]
fn source_pipeline_rejects_live_owner_at_unreachable_when_drop_is_removed() {
    let backend = verified_backend(lower_source(SOURCE));
    let mut forged = backend.resources().clone();
    let function = forged
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("main en Resource SSA");
    let owned_local = function
        .owner_model
        .definitions
        .iter()
        .find_map(|definition| match (&definition.location, &definition.ty) {
            (OwnerLocation::Local(local), Type::String) => Some(*local),
            _ => None,
        })
        .expect("identidad del propietario String fuente");
    let owner_model = &mut function.owner_model;
    let exit = owner_model
        .blocks
        .iter_mut()
        .find(|block| {
            matches!(block.terminator, OwnershipTerminator::Unreachable)
                && block.actions.iter().any(|action| {
                    matches!(
                        action,
                        OwnerAction::Drop { place, .. }
                            if place == &PlacePath::root(owned_local)
                    )
                })
        })
        .expect("Unreachable con Drop del propietario fuente");
    let drop_index = exit
        .actions
        .iter()
        .position(|action| matches!(action, OwnerAction::Drop { .. }))
        .expect("Drop obligatorio");
    exit.actions.remove(drop_index);

    let errors = crate::resource_ir::verify(&forged)
        .expect_err("OwnerModel debe rechazar el propietario vivo en Unreachable");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("propietarios vivos sin Drop")));
}
