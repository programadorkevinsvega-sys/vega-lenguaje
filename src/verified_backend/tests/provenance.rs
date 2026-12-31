use super::*;

#[test]
fn backend_factory_derives_all_views_from_one_frontend_input() {
    let factory: fn(
        crate::ir_lowering::LoweredFrontendModule,
    ) -> Result<VerifiedBackendModule, Vec<String>> = VerifiedBackendModule::lower_and_verify;
    let tokens = crate::lexer::Lexer::new("fn main():\n    print(1 + 2)\n")
        .tokenize()
        .expect("tokens");
    let program = crate::parser::Parser::new(tokens)
        .parse_program()
        .expect("programa");
    let (type_errors, types) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership) =
        crate::checker::check_program_with_facts(&program, types.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let lowered = crate::ir_lowering::lower_for_backend(&program, &types, &ownership)
        .expect("frontend relacionado con la fuente");
    let backend = factory(lowered).expect("un frontend produce el bundle verificado completo");

    assert!(backend.scalar_ssa().is_some());
    crate::resource_ir::verify(backend.resources()).expect("Resource SSA verificada");
    assert_eq!(
        crate::resource_ir::from_low_level(backend.resource_low_level())
            .expect("Resource Low-Level derivado"),
        *backend.resources()
    );
}

#[test]
fn resource_verifier_rejects_low_level_from_another_frontend_compilation() {
    let first = verified_backend(lower_source("fn main():\n    print(1)\n"));
    let second = verified_backend(lower_source("fn main():\n    print(2)\n"));

    let errors = crate::verified_backend::verify_resource_bundle(
        first.resources(),
        second.resource_low_level(),
    )
    .expect_err("Resource SSA no se debe combinar con low-level de otra compilación");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("no corresponden")));
}

#[test]
fn resource_c_emitter_rejects_low_level_from_another_compilation() {
    let first = verified_backend(lower_source("fn main():\n    print(1)\n"));
    let second = verified_backend(lower_source("fn main():\n    print(2)\n"));

    let error = crate::resource_c_codegen::generate_verified(
        first.resources(),
        second.resource_low_level(),
    )
    .expect_err("el emisor C no debe combinar Resource SSA y low-level ajenos");
    assert!(error.message.contains("no corresponden"));
}

#[test]
fn resource_asm_emitter_rejects_low_level_from_another_compilation() {
    let first = verified_backend(lower_source("fn main():\n    print(1)\n"));
    let second = verified_backend(lower_source("fn main():\n    print(2)\n"));

    let errors = crate::asm_string_codegen::generate(
        first.resources(),
        second.resource_low_level(),
        first.drop_plans(),
    )
    .expect_err("el emisor ASM no debe combinar Resource SSA y low-level ajenos");
    assert!(errors.iter().any(|error| error.contains("no corresponden")));
}
