use super::*;
use crate::{checker, lexer::Lexer, parser::Parser, typeck};
use crate::{resource_ir::ResourceSsaModule, verified_ir::FrontendModule};

#[path = "tests/low_level_preservation.rs"]
mod low_level_preservation;
#[path = "tests/map_clone_parity.rs"]
mod map_clone_parity;
#[path = "tests/preservation.rs"]
mod preservation;
#[path = "tests/provenance.rs"]
mod provenance;
#[path = "tests/resource_value_graph.rs"]
mod resource_value_graph;
#[path = "tests/resource_value_graph_codegen_depth.rs"]
mod resource_value_graph_codegen_depth;
#[path = "tests/unreachable_cleanup.rs"]
mod unreachable_cleanup;

fn lower_source(text: &str) -> FrontendModule {
    let tokens = Lexer::new(text).tokenize().expect("tokens");
    let program = Parser::new(tokens).parse_program().expect("programa");
    let (type_errors, type_facts) = typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    crate::ir_lowering::lower(&program, &type_facts, &ownership_facts).expect("frontend verificado")
}

fn verified_backend(frontend: FrontendModule) -> VerifiedBackendModule {
    VerifiedBackendModule::lower_and_verify_unchecked_frontend(frontend)
        .expect("entrada backend verificada")
}

#[test]
fn common_backend_input_contains_verified_scalar_and_resource_views() {
    let lowered = lower_source("fn main():\n    print(1 + 2)\n");
    let backend = verified_backend(lowered);

    assert!(backend.scalar_ssa().is_some());
    assert!(backend
        .scalar_ssa()
        .is_some_and(|module| !module.functions.is_empty()));
    crate::resource_ir::verify(backend.resources()).expect("Resource SSA verificada");
    assert!(backend.drop_plans().is_empty());
}

#[test]
fn common_backend_input_keeps_owner_drop_plans_with_resource_ssa() {
    let lowered = lower_source("fn main():\n    value = \"owned\"\n    print(value)\n");
    assert!(matches!(
        verified_ir::lower_scalar_frontend_if_applicable(&lowered),
        Ok(verified_ir::ScalarLoweringOutcome::Unsupported(_))
    ));
    let backend = verified_backend(lowered);

    assert!(backend.scalar_ssa().is_none());
    crate::resource_ir::verify(backend.resources()).expect("Resource SSA verificada");
    assert!(backend.drop_plans().contains_key(&LayoutType::String));
}

#[test]
fn resource_verifier_rejects_detached_function_metadata_and_value_facts() {
    let source = lower_source("fn main():\n    print(1)\n");
    let frontend = &source;
    let mut resources =
        crate::resource_ir::lower_and_verify(frontend).expect("Resource SSA inicial verificada");

    resources.functions[0].return_type = crate::verified_ir::Type::I64;
    assert!(crate::resource_ir::verify(&resources).is_err());

    resources.functions[0].return_type = crate::verified_ir::Type::Unit;
    resources.functions[0].values[0].ty = crate::verified_ir::Type::Bool;
    assert!(crate::resource_ir::verify(&resources).is_err());
}

#[test]
fn production_backends_consume_the_bound_resource_ssa_instance() {
    let lowered = lower_source("fn main():\n    value = \"owned\"\n    print(value)\n");
    let backend = verified_backend(lowered);

    let c = crate::codegen::generate_from_verified_backend(&backend)
        .expect("C desde Resource SSA enlazada");
    let assembly = crate::asm_codegen::generate_from_verified_backend(&backend)
        .expect("ASM desde Resource SSA enlazada");

    assert!(c.contains("C generado directamente desde Resource SSA verificada"));
    assert!(assembly.contains(".text"));
    assert!(assembly.contains(".globl main"), "{assembly}");
    let low_level = backend.resource_low_level();
    assert!(low_level.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block
                .instructions
                .iter()
                .any(|instruction| instruction.result.is_none())
        })
    }));
    assert_eq!(
        crate::resource_ir::from_low_level(low_level).expect("round-trip Resource low-level"),
        *backend.resources()
    );
}

#[test]
fn c_resource_generation_uses_low_level_value_metadata_without_frontend_snapshot() {
    let lowered = lower_source("fn main():\n    value = \"verified\"\n    print(value)\n");
    let backend = verified_backend(lowered);
    let low_level = backend.resource_low_level().clone();
    let actual = crate::resource_c_codegen::generate_verified(backend.resources(), &low_level)
        .expect("C no consulta snapshot frontend");
    assert!(actual.contains("lg_owned_str_init"), "{actual}");
    assert!(actual.contains("lg_print_str"), "{actual}");
}

#[test]
fn c_support_decisions_use_extracted_module_metadata() {
    let source = lower_source("fn main():\n    print(1)\n");
    let frontend = &source;
    let resources =
        crate::resource_ir::lower_and_verify(frontend).expect("Resource SSA inicial verificada");
    assert!(crate::resource_c_codegen::support_error(&resources).is_none());

    // Resource SSA has no frontend snapshot; support decisions use only
    // the extracted, verified module metadata.
    assert!(crate::resource_c_codegen::support_error(&resources).is_none());
}

#[test]
fn resource_verifier_rejects_forged_extracted_module_metadata() {
    let source = lower_source("fn main():\n    print(1)\n");
    let frontend = &source;
    let mut resources =
        crate::resource_ir::lower_and_verify(frontend).expect("Resource SSA inicial verificada");
    resources.metadata.external_calls.push(String::new());
    assert!(crate::resource_ir::verify(&resources).is_err());
}

#[test]
fn verifier_rejects_resource_ssa_with_unmatched_low_level() {
    let lowered = lower_source("fn main():\n    value = \"owned\"\n    print(value)\n");
    let backend = verified_backend(lowered);
    let detached = ResourceSsaModule::default();
    let errors =
        crate::verified_backend::verify_resource_bundle(&detached, backend.resource_low_level())
            .expect_err("debe rechazar Resource SSA sustituida");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("no corresponde")));
}

#[test]
fn resource_low_level_verification_does_not_relower_the_frontend() {
    let lowered = lower_source("fn main():\n    value = \"owned\"\n    print(value)\n");
    let backend = verified_backend(lowered);
    let linked_resources = backend.resources();
    crate::verified_backend::verify_resource_bundle(linked_resources, backend.resource_low_level())
        .expect("el gate verifica Resource SSA y low-level sin frontend");
}

#[test]
fn resource_and_drop_inputs_are_built_before_backend_boundary() {
    let lowered = lower_source(
        "struct Boxed:\n    value: String\n\nfn main():\n    item = Boxed(\"kept\")\n    print(item.value)\n",
    );
    let backend = verified_backend(lowered);
    assert!(backend.drop_plans().contains_key(&LayoutType::Named {
        name: "Boxed".into(),
        args: Vec::new(),
    }));
}

#[test]
fn backend_bundle_does_not_retain_the_frontend_snapshot() {
    let lowered = lower_source(
        "struct Boxed:\n    value: String\n\nfn main():\n    item = Boxed(\"kept\")\n    print(item.value)\n",
    );
    let backend = verified_backend(lowered);
    assert!(backend
        .resources()
        .metadata
        .layouts
        .iter()
        .any(|layout| layout.name == "Boxed"));
    assert!(backend.drop_plans().contains_key(&LayoutType::Named {
        name: "Boxed".into(),
        args: Vec::new(),
    }));
    let generated = crate::codegen::generate_from_verified_backend(&backend)
        .expect("codegen C usa el bundle autocontenido");
    assert!(generated.contains("Boxed"));
    let asm = crate::asm_codegen::generate_from_verified_backend(&backend)
        .expect("codegen ASM usa el mismo bundle autocontenido");
    assert!(asm.contains("main"));
    assert!(!asm.is_empty(), "ASM bundle emission is empty");
}

#[test]
fn verifier_rejects_resource_low_level_operation_forgery() {
    let lowered = lower_source("fn main():\n    value = \"owned\"\n    print(value)\n");
    let backend = verified_backend(lowered);
    let mut forged = backend.resource_low_level().clone();
    let instruction = forged
        .functions
        .first_mut()
        .and_then(|function| function.blocks.first_mut())
        .and_then(|block| block.instructions.first_mut())
        .expect("operación Resource low-level");
    instruction.kind = crate::resource_ir::ResourceInstructionKind::Evaluate(
        crate::verified_ir::ValueId(u32::MAX),
    );

    let errors = crate::verified_backend::verify_resource_bundle(backend.resources(), &forged)
        .expect_err("debe detectar operación adulterada");
    assert!(errors.iter().any(|error| error
        .message
        .contains("no corresponden a la Resource SSA enlazada")));
}

#[test]
fn resource_list_read_keeps_verified_receiver_argument_and_return_types() {
    let lowered = lower_source("fn main():\n    var values: List[Int] = [4]\n    match values.get(0):\n        Some(value) -> print(value)\n        None -> print(0)\n");
    let backend = verified_backend(lowered);
    let mut resources = backend.resources().clone();
    let read = resources
        .functions
        .iter_mut()
        .flat_map(|function| &mut function.blocks)
        .flat_map(|block| &mut block.instructions)
        .find_map(|instruction| match instruction {
            crate::resource_ir::ResourceInstruction {
                kind: crate::resource_ir::ResourceInstructionKind::ListRead { signature, .. },
                ..
            } => Some(&mut signature.result_type),
            _ => None,
        })
        .expect("ListRead en Resource SSA");
    *read = crate::verified_ir::Type::Bool;
    let errors = crate::resource_ir::verify(&resources)
        .expect_err("el descriptor ListRead adulterado debe rechazarse");
    assert!(errors.iter().any(|error| {
        error
            .message
            .contains("ListRead Get no conserva tipos de argumentos/receptor/retorno")
    }));
}
