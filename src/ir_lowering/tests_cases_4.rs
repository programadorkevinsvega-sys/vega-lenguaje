use crate::checker;
use crate::lexer::Lexer;
use crate::parser::Parser;

use super::super::lower;
use super::{lower_and_verify_source, verify_source};

#[test]
fn c_backend_emits_the_canonical_owner_identity_manifest() {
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
    let mut frontend = lower(&program, &type_facts, &ownership_facts)
        .unwrap_or_else(|errors| panic!("lowering: {errors:#?}"));
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("runtime instances: {errors:#?}"));
    let plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("Drop plans: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let generated =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
            .unwrap_or_else(|errors| panic!("C backend: {errors:#?}"));
    assert!(generated.contains("vega_owner_identity_manifest"));
    assert!(
        generated.contains("{0u, 0u, 0u}"),
        "el OwnerId del parámetro own debe conservarse"
    );
}

#[test]
fn resource_ssa_c_backend_transfers_string_own_parameters_and_returns() {
    let source = include_str!("../../tests/seguridad/positivos/resource_ssa_string_transfer.lang");
    let module = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering String own/return: {errors:#?}"));
    let mut frontend = module;
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA String: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("runtime instances String: {errors:#?}"));
    let plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("Drop plans String: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let generated =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
            .unwrap_or_else(|errors| panic!("C Resource SSA String: {errors:#?}"));
    assert!(generated.contains("C generado directamente desde Resource SSA verificada"));
    assert!(generated.contains("lg_owned_str_init"));
    assert!(generated.contains("lg_owned_str_move"));
    assert!(generated.contains("lg_owned_str_drop"));
}

#[test]
fn lowers_the_repository_option_result_example_with_copy_receivers() {
    let source = include_str!("../../tests/seguridad/positivos/option_result.lang");
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn lowers_try_into_explicit_propagation_edges_with_cleanup() {
    let source = include_str!("../../tests/seguridad/positivos/option_result.lang");
    let module = lower_and_verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let frontend = module;
    assert!(frontend.functions.iter().any(|function| {
        function.ownership_cfg.blocks.iter().any(|block| {
            matches!(
                &block.terminator,
                crate::ownership_cfg::OwnershipTerminator::Try { .. }
            )
        })
    }));
    assert!(frontend.functions.iter().any(|function| {
        function.ownership_cfg.blocks.iter().any(|block| {
            matches!(
                &block.terminator,
                crate::ownership_cfg::OwnershipTerminator::Propagate { .. }
            )
        })
    }));
}

#[test]
fn tracks_owned_expression_temporaries_and_moves_them_into_bindings() {
    let source = r#"
fn build() -> String:
    "Vega" + " language"

fn main():
    value = build()
    print(value)
"#;
    let module = lower_and_verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let frontend = module;
    let main = frontend
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main");
    assert!(!main.temporary_values.is_empty());
    let temporary_locals: std::collections::BTreeSet<_> = main
        .temporary_values
        .iter()
        .map(|(_, local)| *local)
        .collect();
    assert!(temporary_locals.iter().any(|local| {
        main.locals
            .get(local.0 as usize)
            .is_some_and(|decl| decl.name.starts_with("$tmp_"))
    }));
    let events: Vec<_> = main
        .ownership_cfg
        .blocks
        .iter()
        .flat_map(|block| block.events())
        .collect();
    assert!(events.iter().any(|event| matches!(
        event,
        crate::ownership_cfg::OwnershipEvent::Move { place }
            if temporary_locals.contains(&place.local)
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        crate::ownership_cfg::OwnershipEvent::Drop { place, .. }
            if temporary_locals.contains(&place.local)
    )));
}

#[test]
fn lowers_the_repository_maps_example_with_typed_keys() {
    let source = include_str!("../../ejemplos/mapas.lang");
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn lowers_the_repository_hola_example_with_copy_parameters() {
    let source = include_str!("../../ejemplos/hola.lang");
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn lowers_the_repository_generic_example() {
    let source = include_str!("../../ejemplos/genericos.lang");
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn monomorphized_functions_receive_concrete_drop_layouts() {
    let module = lower_and_verify_source(include_str!("../../ejemplos/genericos.lang"))
        .unwrap_or_else(|errors| panic!("{errors:#?}"));
    let frontend = module;

    assert!(frontend
        .functions
        .iter()
        .all(|function| function.generic_params.is_empty()));
    assert!(frontend
        .functions
        .iter()
        .any(|function| function.name.starts_with("intercambiar__")));
    assert!(frontend
        .functions
        .iter()
        .any(|function| function.name.starts_with("primero__")));
    assert!(frontend
        .functions
        .iter()
        .any(|function| function.name.starts_with("valor_o__")));

    let int_instance = frontend
        .monomorphized_instances
        .iter()
        .find(|instance| instance.function == "intercambiar__Int")
        .expect("instancia concreta intercambiar[Int]");
    assert_eq!(
        int_instance.type_args,
        vec![crate::runtime_semantics::ConcreteType::I64],
    );
    assert!(!int_instance.requires_drop_glue());
    assert!(!int_instance.layout_fingerprint.is_empty());

    let string_instance = frontend
        .monomorphized_instances
        .iter()
        .find(|instance| instance.function == "intercambiar__Str")
        .expect("instancia concreta intercambiar[String]");
    assert_eq!(
        string_instance.type_args,
        vec![crate::runtime_semantics::ConcreteType::String],
    );
    assert!(string_instance.requires_drop_glue());
    assert!(string_instance
        .drop_fingerprint
        .as_deref()
        .is_some_and(|value| !value.is_empty()));

    let plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("planes Drop concretos: {errors:#?}"));
    let concrete = crate::verified_ir::LayoutType::Named {
        name: "Par".into(),
        args: vec![crate::verified_ir::LayoutType::String],
    };
    assert!(
        plans.contains_key(&concrete),
        "Par[String] debe tener un plan Drop"
    );
    let plan = plans.get(&concrete).expect("Drop plan para Par[String]");
    assert!(plan.is_fully_executable());
    assert!(plan
        .functions
        .contains_key(&crate::verified_ir::LayoutType::String));
    let verified = crate::drop_glue::verify_type_layouts(&frontend.layouts)
        .expect("layouts fuente verificados");
    let physical = crate::drop_glue::compute_type_layout(
        &verified,
        &concrete,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .expect("layout físico de Par[String]");
    assert!(physical.size >= 2 * 24);
}

#[test]
fn resolves_nested_generic_result_return_from_context() {
    let source = r#"
fn build() -> Result[Int, Error]:
    Ok(42)

fn main():
    print(1)
"#;
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn lowers_implicit_returns_through_if_branches() {
    let source = r#"
fn choose(flag: Bool) -> Int:
    if flag:
        10
    else:
        20

fn main():
    print(choose(true))
"#;
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}
