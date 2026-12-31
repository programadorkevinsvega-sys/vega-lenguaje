use super::*;
use crate::resource_ir::{ResourceInstruction, ResourceInstructionKind};
use crate::verified_ir::{Type, ValueId};

fn lower_resources(source: &str) -> (FrontendModule, ResourceSsaModule) {
    let frontend = lower_source(source);
    let lowered =
        crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA inicial verificada");
    (frontend, lowered)
}

fn rejects(frontend: &FrontendModule, resources: &ResourceSsaModule, expected: &str) {
    let errors = crate::resource_ir::verify_frontend_relation(frontend, resources)
        .expect_err("la mutación debe romper la relación frontend→Resource SSA");
    assert!(
        errors.iter().any(|error| error.message.contains(expected)),
        "diagnóstico esperado {expected:?}; recibidos: {errors:#?}"
    );
}

#[test]
fn relation_accepts_verified_scalar_and_owned_programs() {
    for source in [
        "fn main():\n    print(1 + 2)\n",
        "fn main():\n    value = \"owned\"\n    print(value)\n",
    ] {
        let (frontend, resources) = lower_resources(source);
        crate::resource_ir::verify_frontend_relation(&frontend, &resources)
            .expect("relación directa de cada representación");
    }
}

#[test]
fn relation_rejects_a_changed_function_signature() {
    let (frontend, mut resources) = lower_resources("fn main():\n    print(1)\n");
    resources.functions[0].return_type = Type::I64;
    rejects(&frontend, &resources, "firma o identidad de función");
}

#[test]
fn relation_rejects_a_missing_function_or_value_definition() {
    let (frontend, mut resources) =
        lower_resources("fn first():\n    print(1)\n\nfn main():\n    first()\n");
    resources.functions.pop();
    rejects(&frontend, &resources, "cantidad de funciones");

    let (frontend, mut resources) = lower_resources("fn main():\n    print(1)\n");
    resources.functions[0].values.pop();
    rejects(&frontend, &resources, "ValueId no preservado");
}

#[test]
fn relation_rejects_changed_value_identity_type_or_operation() {
    let (frontend, mut resources) = lower_resources("fn main():\n    print(1)\n");
    resources.functions[0].values[0].ty = Type::Bool;
    rejects(&frontend, &resources, "ValueId no preservado");

    let (frontend, mut resources) = lower_resources("fn main():\n    print(1)\n");
    resources.functions[0].values[0].id = ValueId(9);
    rejects(&frontend, &resources, "ValueId no preservado");

    let (frontend, mut resources) = lower_resources("fn main():\n    print(1)\n");
    resources.functions[0].values[0].kind = crate::resource_ir::ResourceValueOperation::I64(2);
    rejects(&frontend, &resources, "ValueId no preservado");
}

#[test]
fn relation_rejects_a_changed_control_flow_route() {
    let (frontend, mut resources) = lower_resources(
        "fn main():\n    if true:\n        print(1)\n    else:\n        print(2)\n",
    );
    resources.functions[0].blocks[0].terminator =
        crate::ownership_cfg::OwnershipTerminator::Unreachable;
    rejects(&frontend, &resources, "bloque o terminador Resource SSA");
}

#[test]
fn relation_rejects_move_rewritten_as_read() {
    let (frontend, mut resources) = lower_resources(
        "fn main():\n    original = \"owned\"\n    moved = original\n    print(moved)\n",
    );
    let instruction = resources.functions[0].blocks[0]
        .instructions
        .iter_mut()
        .find(|instruction| matches!(instruction.kind, ResourceInstructionKind::MoveOwner { .. }))
        .expect("movimiento Resource SSA");
    let ResourceInstructionKind::MoveOwner { place } = &instruction.kind else {
        unreachable!()
    };
    instruction.kind = ResourceInstructionKind::ReadOwner {
        place: place.clone(),
    };
    rejects(&frontend, &resources, "no corresponde al siguiente evento");
}

#[test]
fn relation_preserves_borrow_loan_identity() {
    let (frontend, mut resources) =
        lower_resources("fn main():\n    var values: List[Int] = [1]\n    values.push(2)\n");
    let instruction = resources.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find(|instruction| {
            matches!(
                instruction.kind,
                ResourceInstructionKind::BorrowOwner { .. }
            )
        })
        .expect("préstamo Resource SSA");
    let ResourceInstructionKind::BorrowOwner { loan, .. } = &mut instruction.kind else {
        unreachable!()
    };
    loan.0 += 1;
    rejects(&frontend, &resources, "no corresponde al siguiente evento");

    let (frontend, mut resources) =
        lower_resources("fn main():\n    var values: List[Int] = [1]\n    values.push(2)\n");
    let instruction = resources.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find(|instruction| {
            matches!(
                instruction.kind,
                ResourceInstructionKind::BorrowOwner { .. }
            )
        })
        .expect("préstamo Resource SSA");
    let ResourceInstructionKind::BorrowOwner { holder, .. } = &mut instruction.kind else {
        unreachable!()
    };
    *holder = holder.map_or(Some(crate::verified_ir::LocalId(0)), |_| None);
    rejects(&frontend, &resources, "no corresponde al siguiente evento");
}

#[test]
fn relation_preserves_conditional_loan_ends() {
    let source = r#"
import rust_math

extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text

fn main():
    var text = "borrow"
    if true:
        borrowed = rust_math.prefix(text)
        print(borrowed)
    else:
        print("not borrowed")
"#;
    let (frontend, mut resources) = lower_resources(source);
    let end = frontend.functions[0]
        .ownership_cfg
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            crate::ownership_cfg::OwnershipInstruction::Event(
                crate::ownership_cfg::OwnershipEvent::EndBorrowIfActive { loan },
            ) => Some(*loan),
            _ => None,
        })
        .expect("fin de préstamo condicional en la rama");
    let resource_end = resources.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find(|instruction| {
            matches!(
                instruction.kind,
                ResourceInstructionKind::EndResourceBorrow {
                    loan,
                    conditional: true
                } if loan == end
            )
        })
        .expect("fin de préstamo condicional en Resource SSA");
    let ResourceInstructionKind::EndResourceBorrow { conditional, .. } = &mut resource_end.kind
    else {
        unreachable!()
    };
    *conditional = false;
    rejects(&frontend, &resources, "no corresponde al siguiente evento");
}

#[test]
fn relation_rejects_terminal_owner_leaks_and_duplicate_drops() {
    let source = "fn main():\n    value = \"owned\"\n";
    let (frontend, mut resources) = lower_resources(source);
    let block = resources.functions[0]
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
    let drop = block.instructions.remove(index);
    rejects(&frontend, &resources, "no corresponde al siguiente evento");

    let (frontend, mut resources) = lower_resources(source);
    let block = resources.functions[0]
        .blocks
        .iter_mut()
        .find(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(instruction.kind, ResourceInstructionKind::DropOwner { .. })
            })
        })
        .expect("bloque con Drop");
    block.instructions.push(drop);
    rejects(&frontend, &resources, "instrucción Resource SSA extra");
}

#[test]
fn relation_rejects_an_unjustified_resource_operation() {
    let (frontend, mut resources) = lower_resources("fn main():\n    print(1)\n");
    resources.functions[0].blocks[0]
        .instructions
        .push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::Evaluate(ValueId(0)),
        });
    rejects(&frontend, &resources, "instrucción Resource SSA extra");
}

#[test]
fn relation_rejects_a_missing_owner_transfer_call() {
    let source = "fn identity(value: own String) -> String:\n    return value\n\nfn main():\n    value = \"transfer\"\n    moved = identity(value)\n    print(moved)\n";
    let (frontend, mut resources) = lower_resources(source);
    let actions = &mut resources.functions[1].owner_model.blocks[0].actions;
    let index = actions
        .iter()
        .position(|action| matches!(action, crate::owner_model::OwnerAction::TransferCall { .. }))
        .expect("transferencia interfuncional");
    actions.remove(index);
    rejects(&frontend, &resources, "omite la transferencia own");
}

#[test]
fn relation_rejects_a_missing_terminal_return_transfer() {
    let (frontend, mut resources) =
        lower_resources("fn identity(value: own String) -> String:\n    return value\n");
    let actions = &mut resources.functions[0].owner_model.blocks[0].actions;
    let index = actions
        .iter()
        .position(|action| matches!(action, crate::owner_model::OwnerAction::Return { .. }))
        .expect("transferencia de retorno");
    actions.remove(index);
    rejects(&frontend, &resources, "no transfiere el valor propietario");
}

#[test]
fn relation_rejects_layout_and_specialization_metadata_mutations() {
    let (frontend, mut resources) = lower_resources(
        "struct Boxed:\n    value: String\n\nfn main():\n    value = Boxed(\"owned\")\n",
    );
    resources.metadata.layouts[0].name = "Changed".into();
    rejects(
        &frontend,
        &resources,
        "metadata, layouts o especializaciones",
    );

    let source = "fn identity[T](value: own T) -> T:\n    return value\n\nfn main():\n    number = identity(1)\n    text = identity(\"owned\")\n    print(number)\n    print(text)\n";
    let (frontend, mut resources) = lower_resources(source);
    assert!(!resources.metadata.specializations.is_empty());
    resources.metadata.specializations[0].type_args[0] = Type::String;
    rejects(
        &frontend,
        &resources,
        "metadata, layouts o especializaciones",
    );
}

#[test]
fn resource_local_ids_distinguish_shadowed_bindings() {
    let (frontend, resources) = lower_resources(
        "fn main():\n    var value: String = \"outer\"\n    if true:\n        var value: String = \"inner\"\n        print(value)\n    print(value)\n",
    );
    crate::resource_ir::verify_frontend_relation(&frontend, &resources)
        .expect("shadowing preserva LocalId por binding");
    let function = &frontend.functions[0];
    let shadows = function
        .locals
        .iter()
        .filter(|local| local.name == "value")
        .collect::<Vec<_>>();
    assert_eq!(shadows.len(), 2);
    assert_ne!(shadows[0].id, shadows[1].id);
    let mut altered = resources.clone();
    altered.functions[0].locals[shadows[1].id.0 as usize].0 = shadows[0].id;
    rejects(&frontend, &altered, "identidad LocalId");
    for shadow in shadows {
        assert!(resources.functions[0]
            .locals
            .iter()
            .any(|(id, ty, _)| *id == shadow.id && *ty == shadow.ty));
        assert!(resources.functions[0].values.iter().any(|value| {
            matches!(value.kind, crate::resource_ir::ResourceValueOperation::Local(id) if id == shadow.id)
        }));
    }
}
