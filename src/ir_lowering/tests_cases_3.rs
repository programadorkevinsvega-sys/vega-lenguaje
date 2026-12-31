use crate::checker;
use crate::lexer::Lexer;
use crate::parser::Parser;

use super::super::lower;
use super::{lower_and_verify_source, verify_source};
use crate::verified_ir::ValueId;

#[test]
fn canonical_gate_rejects_mismatched_map_calls_or_containers() {
    let source = r#"
fn main():
    var values: Map[Int, Int] = {1: 2}
    found = values.get(1)
    values.insert(2, 3)
"#;
    let module = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering de Map: {errors:#?}"));
    let frontend = &module;
    let resource = crate::resource_ir::lower_and_verify(frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA Map: {errors:#?}"));
    let resource_low_level = crate::resource_ir::lower_to_low_level(&resource);

    let mut wrong_read_call = resource.clone();
    let read = wrong_read_call.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find_map(|instruction| match instruction {
            crate::resource_ir::ResourceInstruction {
                kind: crate::resource_ir::ResourceInstructionKind::MapRead { call, .. },
                ..
            } => Some(call),
            _ => None,
        })
        .expect("MapRead");
    *read = ValueId(u32::MAX);
    assert!(
        crate::verified_backend::verify_resource_bundle(&wrong_read_call, &resource_low_level,)
            .is_err(),
        "el gate canónico debe rechazar un call MapRead inexistente"
    );

    let mut wrong_mutation_container = resource;
    let mutation = wrong_mutation_container.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find_map(|instruction| match instruction {
            crate::resource_ir::ResourceInstruction {
                kind:
                    crate::resource_ir::ResourceInstructionKind::MapMutate {
                        container,
                        operation: crate::resource_ir::MapOperation::Insert,
                        ..
                    },
                ..
            } => Some(container),
            _ => None,
        })
        .expect("MapMutate Insert");
    *mutation = ValueId(0);
    assert!(
        crate::verified_backend::verify_resource_bundle(
            &wrong_mutation_container,
            &resource_low_level,
        )
        .is_err(),
        "el gate canónico debe rechazar un contenedor MapMutate alterado"
    );
}

#[test]
fn lowers_own_parameter_of_copy_type_as_copy_not_move() {
    let source = r#"
fn consume(value: own Int) -> Int:
    value

fn main():
    print(consume(2))
"#;
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn lowers_owned_arguments_and_read_only_intrinsics() {
    let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    var greeting = "Vega"
    consume(greeting)
"#;
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn owner_identities_are_distinct_from_locals_ssa_values_and_allocations_in_pipeline() {
    let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    print(1)
    var greeting = "Vega"
    var items = ["allocation"]
    consume(greeting)
"#;
    let module = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("pipeline rechazó el programa válido: {errors:#?}"));
    let frontend = &module;
    let resource = crate::resource_ir::lower_and_verify(frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA/OwnerModel: {errors:#?}"));

    let mut identities = std::collections::BTreeSet::new();
    let mut kinds = std::collections::BTreeSet::new();
    let mut saw_ssa_identity_independent_of_value_id = false;
    let mut direct_value_bindings = 0usize;
    let mut location_alias_bindings = 0usize;
    for function in &resource.functions {
        for definition in &function.owner_model.definitions {
            assert_eq!(definition.id.function, function.owner_model.function_index);
            assert!(definition.ty.is_resource());
            assert!(
                identities.insert(definition.id),
                "identidad repetida: {:?}",
                definition.id
            );
            kinds.insert(definition.id.kind);
            match &definition.origin {
                crate::owner_model::OwnerOrigin::OwnParameter { .. } => {
                    assert_eq!(
                        definition.id.kind,
                        crate::owner_model::OwnerIdentityKind::Parameter
                    );
                }
                crate::owner_model::OwnerOrigin::SsaValue { value } => {
                    assert_eq!(
                        definition.id.kind,
                        crate::owner_model::OwnerIdentityKind::SsaValue
                    );
                    saw_ssa_identity_independent_of_value_id |= definition.id.index != value.0;
                    assert!(frontend.functions.iter().any(|candidate| {
                        candidate
                            .expressions
                            .iter()
                            .any(|expression| expression.id == *value)
                    }));
                }
                crate::owner_model::OwnerOrigin::Field { value, parent, .. } => {
                    assert_eq!(
                        definition.id.kind,
                        crate::owner_model::OwnerIdentityKind::SsaValue
                    );
                    saw_ssa_identity_independent_of_value_id |= definition.id.index != value.0;
                    assert!(frontend.functions.iter().any(|candidate| {
                        candidate
                            .expressions
                            .iter()
                            .any(|expression| expression.id == *value || expression.id == *parent)
                    }));
                }
                crate::owner_model::OwnerOrigin::LocalStorage { .. } => {
                    assert_eq!(
                        definition.id.kind,
                        crate::owner_model::OwnerIdentityKind::LocalStorage
                    );
                }
            }
        }
    }
    assert!(kinds.contains(&crate::owner_model::OwnerIdentityKind::Parameter));
    assert!(kinds.contains(&crate::owner_model::OwnerIdentityKind::SsaValue));
    assert!(kinds.contains(&crate::owner_model::OwnerIdentityKind::LocalStorage));
    for function in &resource.functions {
        for binding in &function.owner_model.value_bindings {
            assert!(binding.ty.is_resource());
            if let Some(owner) = binding.owner {
                direct_value_bindings += 1;
                let definition = function
                    .owner_model
                    .definitions
                    .iter()
                    .find(|definition| definition.id == owner)
                    .expect("binding directo tiene definición");
                assert_eq!(definition.location, binding.location);
                assert_eq!(definition.ty, binding.ty);
            } else {
                location_alias_bindings += 1;
                assert!(matches!(
                    binding.location,
                    crate::owner_model::OwnerLocation::Local(_)
                ));
            }
        }
    }
    assert!(
        direct_value_bindings > 0,
        "faltan asociaciones SSA -> OwnerId"
    );
    assert!(
        location_alias_bindings > 0,
        "faltan asociaciones SSA -> ubicación propietaria"
    );
    assert!(
        saw_ssa_identity_independent_of_value_id,
        "OwnerId no debe reutilizar el índice de ValueId"
    );
    assert!(resource
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.instructions)
        .any(|instruction| matches!(
            instruction,
            crate::resource_ir::ResourceInstruction {
                kind: crate::resource_ir::ResourceInstructionKind::Allocate { .. },
                ..
            }
        )));
}

#[test]
fn invalid_owner_identity_is_rejected_before_both_backends() {
    let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    var greeting = "Vega"
    consume(greeting)
"#;
    let tokens = Lexer::new(source).tokenize().expect("tokens");
    let program = Parser::new(tokens).parse_program().expect("AST");
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let module = lower(&program, &type_facts, &ownership_facts)
        .unwrap_or_else(|errors| panic!("lowering: {errors:#?}"));
    let frontend = &module;
    let mut resources = crate::resource_ir::lower_and_verify(frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
    let owner_function = resources
        .functions
        .iter_mut()
        .find(|function| function.name == "consume")
        .expect("consume OwnerModel");
    let duplicate = owner_function
        .owner_model
        .definitions
        .first()
        .expect("own parameter identity")
        .clone();
    owner_function.owner_model.definitions.push(duplicate);

    let resource_low_level = crate::resource_ir::lower_to_low_level(&resources);
    let verified = crate::verified_backend::verify_resource_bundle(&resources, &resource_low_level);
    assert!(
        verified.is_err(),
        "el verificador aceptó un OwnerId duplicado"
    );
    let c = crate::codegen::generate_verified_with_resources(
        &resources,
        &resource_low_level,
        &std::collections::BTreeMap::new(),
    );
    assert!(c.is_err(), "backend C aceptó un OwnerId inválido");
    let asm = crate::asm_codegen::generate_verified_with_resources(
        &resources,
        &resource_low_level,
        &std::collections::BTreeMap::new(),
    );
    assert!(asm.is_err(), "backend ASM aceptó un OwnerId inválido");
}
