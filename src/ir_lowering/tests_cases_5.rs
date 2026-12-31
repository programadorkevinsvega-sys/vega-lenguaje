use crate::ir_lowering::borrow_contracts::collect_borrow_contracts;

use super::super::lower;
use super::lower_and_verify_source;
use super::verified_ir;

#[test]
fn stdlib_network_request_gets_its_verified_recursive_string_layout() {
    let module = lower_and_verify_source(include_str!("../../ejemplos/servidor.lang"))
        .unwrap_or_else(|errors| panic!("{errors:#?}"));
    let frontend = &module;
    let request = frontend
        .layouts
        .iter()
        .find(|layout| layout.name == "Request")
        .expect("builtin Request layout");
    let crate::verified_ir::FrontendTypeLayoutKind::Struct { fields } = &request.kind else {
        panic!("Request de net debe ser un struct");
    };
    assert_eq!(
        fields
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>(),
        vec!["method", "path", "body", "headers"],
    );
    assert!(fields
        .iter()
        .all(|field| field.ty == crate::verified_ir::LayoutType::String));

    let verified = crate::drop_glue::verify_type_layouts(&frontend.layouts).unwrap();
    let request_layout = crate::drop_glue::compute_type_layout(
        &verified,
        &crate::verified_ir::LayoutType::Named {
            name: "Request".into(),
            args: vec![],
        },
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap();
    assert_eq!((request_layout.size, request_layout.align), (96, 8));
    let plan = crate::drop_glue::DropGluePlan::build(
        &verified,
        crate::verified_ir::LayoutType::Named {
            name: "Request".into(),
            args: vec![],
        },
    )
    .unwrap()
    .unwrap();
    let crate::drop_glue::DropGlueBody::Struct { fields } =
        plan.functions.get(&plan.root).expect("Request Drop glue")
    else {
        panic!("Request debe tener glue estructural");
    };
    assert_eq!(fields.len(), 4);
    assert!(fields
        .iter()
        .all(|field| field.ty == crate::verified_ir::LayoutType::String));
    assert!(plan.is_fully_executable());
}

#[test]
fn source_lowering_preserves_and_verifies_struct_enum_and_external_layouts() {
    let source = r#"import probe
extern probe:
    type Token
struct Inner:
    token: probe.Token
    text: String
enum Envelope:
    Data(Inner, probe.Token)
    Empty
fn main():
    print("ok")
"#;
    let tokens = crate::lexer::Lexer::new(source).tokenize().unwrap();
    let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let module = lower(&program, &type_facts, &ownership_facts).unwrap();
    let frontend = &module;
    assert_eq!(frontend.layouts.len(), 4);
    assert!(frontend
        .layouts
        .iter()
        .any(|layout| layout.name == "Request"));
    assert!(frontend.layouts.iter().any(|layout| layout.name == "Inner"));
    assert!(frontend
        .layouts
        .iter()
        .any(|layout| layout.name == "Envelope"));
    assert!(frontend.layouts.iter().any(|layout| {
        layout.name == "probe.Token"
            && matches!(
                &layout.kind,
                crate::verified_ir::FrontendTypeLayoutKind::Opaque {
                    destructor: crate::verified_ir::DestructorContract::C { symbol }
                } if symbol == "vega_probe_Token_drop"
            )
    }));
    crate::verified_ir::verify_frontend(&module).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn resource_ir_rejects_struct_constructor_fields_with_mismatched_types() {
    let module = lower_and_verify_source(
            "struct Pair:\n    text: String\n    count: Int\nfn main():\n    pair = Pair(\"owned\", 7)\n    print(pair.count)\n",
        )
        .expect("programa Vega válido");
    let frontend = &module;
    let mut resources =
        crate::resource_ir::lower_and_verify(frontend).expect("Resource SSA de constructor válido");
    let arguments =
        resources.functions[0]
            .blocks
            .iter_mut()
            .flat_map(|block| &mut block.instructions)
            .find_map(|instruction| match instruction {
                crate::resource_ir::ResourceInstruction {
                    kind:
                        crate::resource_ir::ResourceInstructionKind::ConstructStruct {
                            arguments, ..
                        },
                    ..
                } => Some(arguments),
                _ => None,
            })
            .expect("ConstructStruct");
    arguments.swap(0, 1);

    let errors = crate::resource_ir::verify(&resources)
        .expect_err("el IR debe rechazar campos con tipos permutados");
    assert!(errors
        .iter()
        .any(|error| { error.message.contains("no coincide con el layout concreto") }));
}

#[test]
fn collects_external_from_contracts_for_free_functions_and_methods() {
    let source = r#"
extern "Rust" rust_math:
    type TextSource
    fn prefix(text: read String) -> str from text
    fn source_view(self: read rust_math.TextSource) -> str from self
"#;
    let tokens = crate::lexer::Lexer::new(source).tokenize().expect("lexer");
    let program = crate::parser::Parser::new(tokens)
        .parse_program()
        .expect("parser");
    let contracts = collect_borrow_contracts(&program);
    assert!(contracts.iter().any(|contract| {
        contract.callee == "rust_math::prefix"
            && contract.params == vec!["text".to_string()]
            && contract.return_origin == "text"
    }));
    assert!(contracts.iter().any(|contract| {
        contract.callee == "rust_math.TextSource.source_view"
            && contract.params == vec!["self".to_string()]
            && contract.return_origin == "self"
    }));
}

#[test]
fn verified_ir_preserves_exact_utf8_string_bytes_and_byte_lengths() {
    let source = r#"
fn main():
    print("")
    print("Aé🙂")
"#;
    let module = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("String UTF-8 lowering: {errors:#?}"));
    let frontend = module;
    let main = frontend
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main");

    let literals: Vec<_> = main
        .expressions
        .iter()
        .filter_map(|expression| {
            expression.kind.string_utf8_bytes().map(|bytes| {
                (
                    expression.ty.clone(),
                    bytes.to_vec(),
                    expression.kind.string_byte_len(),
                )
            })
        })
        .collect();

    assert_eq!(
        literals.len(),
        2,
        "ambos literales deben sobrevivir al lowering"
    );
    assert_eq!(literals[0].0, verified_ir::Type::String);
    assert_eq!(literals[0].1, b"");
    assert_eq!(literals[0].2, Some(0));
    assert_eq!(literals[1].0, verified_ir::Type::String);
    assert_eq!(literals[1].1, "Aé🙂".as_bytes());
    assert_eq!(literals[1].2, Some("Aé🙂".len()));
    assert_eq!("Aé🙂".len(), 7, "UTF-8 usa longitud en bytes");
}
