use std::collections::HashSet;

use crate::ast::{FnDecl, Item, Program};
use crate::checker::{self, OwnershipFacts};
use crate::ir_lowering::{self, FunctionLowerer};
use crate::typeck::{self, TypeFacts};
use crate::verified_ir::{
    FrontendAccess, FrontendBinaryOp, FrontendExpressionKind, FrontendStatementKind, ParamMode,
    Type,
};
use crate::{lexer::Lexer, parser::Parser};

fn analyzed(
    source: &str,
) -> (
    Program,
    TypeFacts,
    OwnershipFacts,
    crate::verified_ir::FrontendModule,
) {
    let tokens = Lexer::new(source).tokenize().expect("tokens");
    let program = Parser::new(tokens).parse_program().expect("programa");
    let (type_errors, types) = typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership) = checker::check_program_with_facts(&program, types.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let frontend = ir_lowering::lower(&program, &types, &ownership).expect("lowering verificado");
    (program, types, ownership, frontend)
}

fn source_function<'a>(program: &'a Program, name: &str) -> &'a FnDecl {
    program
        .items
        .iter()
        .find_map(|item| match item {
            Item::Fn(function) if function.name == name => Some(function),
            _ => None,
        })
        .expect("función fuente")
}

fn verify(
    program: &Program,
    types: &TypeFacts,
    ownership: &OwnershipFacts,
    function: &crate::verified_ir::FrontendFunction,
) -> Result<(), Vec<crate::verified_ir::Diagnostic>> {
    let source = source_function(program, &function.name);
    let copy_types = HashSet::new();
    let module_names = HashSet::new();
    let lowerer = FunctionLowerer::new(
        source,
        source.name.clone(),
        None,
        types,
        ownership,
        &copy_types,
        &module_names,
    );
    lowerer.verify_source_body(
        function,
        source.body.as_deref().unwrap_or(&[]),
        function.return_type != Type::Unit,
    )
}

#[test]
fn accepts_source_semantics_when_types_accesses_and_control_flow_match() {
    let (program, types, ownership, frontend) = analyzed("fn main():\n    print(1 + 2)\n");
    verify(&program, &types, &ownership, &frontend.functions[0])
        .expect("la relación fuente/IR debe validar");
}

#[test]
fn rejects_expression_type_changed_after_lowering() {
    let (program, types, ownership, mut frontend) = analyzed("fn main():\n    print(1 + 2)\n");
    let expression = frontend.functions[0]
        .expressions
        .iter_mut()
        .find(|expression| matches!(expression.kind, FrontendExpressionKind::Binary { .. }))
        .expect("expresión binaria");
    expression.ty = Type::Bool;

    let errors = verify(&program, &types, &ownership, &frontend.functions[0])
        .expect_err("el cambio de tipo debe rechazarse");
    assert!(errors.iter().any(|error| error.message.contains("typeck")));
}

#[test]
fn rejects_function_signature_changed_after_lowering() {
    let (program, types, ownership, mut frontend) =
        analyzed("fn answer() -> Int:\n    return 42\n");
    frontend.functions[0].return_type = Type::Bool;

    let errors = verify(&program, &types, &ownership, &frontend.functions[0])
        .expect_err("la firma alterada debe rechazarse");
    assert!(errors.iter().any(|error| error.message.contains("retorno")));
}

#[test]
fn rejects_source_branch_or_early_return_removed_from_frontend() {
    let source = "fn choose(flag: Bool) -> Int:\n    if flag:\n        return 1\n    else:\n        return 2\n";
    let (program, types, ownership, mut frontend) = analyzed(source);
    let Some(crate::verified_ir::FrontendStatement {
        kind: FrontendStatementKind::If { else_body, .. },
    }) = frontend.functions[0].body.first_mut()
    else {
        panic!("rama if esperada");
    };
    *else_body = None;

    let errors = verify(&program, &types, &ownership, &frontend.functions[0])
        .expect_err("la rama fuente perdida debe rechazarse");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("ramas if/else")));
}

#[test]
fn rejects_ownership_access_changed_from_read_to_move() {
    let (program, types, ownership, mut frontend) =
        analyzed("fn main():\n    value = \"owned\"\n    print(value)\n");
    let local_names = frontend.functions[0]
        .locals
        .iter()
        .map(|local| local.name.clone())
        .collect::<Vec<_>>();
    let expression = frontend.functions[0]
        .expressions
        .iter_mut()
        .find(|expression| {
            matches!(
                &expression.kind,
                FrontendExpressionKind::Local(local)
                    if local_names[local.0 as usize] == "value"
            )
        })
        .expect("uso local");
    expression.access = FrontendAccess::Own;

    let errors = verify(&program, &types, &ownership, &frontend.functions[0])
        .expect_err("el movimiento no puede sustituir una lectura");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("ownership")));
}

#[test]
fn rejects_operator_changed_after_lowering() {
    let (program, types, ownership, mut frontend) = analyzed("fn main():\n    print(7 + 1)\n");
    let binary = frontend.functions[0]
        .expressions
        .iter_mut()
        .find(|expression| matches!(expression.kind, FrontendExpressionKind::Binary { .. }))
        .expect("operación binaria");
    if let FrontendExpressionKind::Binary { op, .. } = &mut binary.kind {
        *op = FrontendBinaryOp::Sub;
    }
    let errors = verify(&program, &types, &ownership, &frontend.functions[0])
        .expect_err("el operador alterado debe rechazarse");
    assert!(errors.iter().any(|error| error.message.contains("forma")));
}

#[test]
fn rejects_call_argument_contract_changed_after_lowering() {
    let (program, types, ownership, mut frontend) = analyzed(
        "fn identity(value: Int) -> Int:\n    return value\n\nfn main():\n    print(identity(7))\n",
    );
    let main = frontend
        .functions
        .iter_mut()
        .find(|f| f.name == "main")
        .unwrap();
    let call = main
        .expressions
        .iter_mut()
        .find(|expression| matches!(expression.kind, FrontendExpressionKind::Call { .. }))
        .expect("llamada");
    let FrontendExpressionKind::Call {
        expected_argument_types,
        ..
    } = &mut call.kind
    else {
        unreachable!();
    };
    expected_argument_types[0] = Type::Bool;
    let errors = verify(&program, &types, &ownership, main)
        .expect_err("el tipo esperado alterado debe rechazarse");
    assert!(errors.iter().any(|error| error.message.contains("typeck")));
}

#[test]
fn accepts_mutable_parameter_modes_for_disjoint_fields_without_callsite_mut() {
    analyzed(
        "struct Cell:\n    value: Int\n\nstruct Pair:\n    left: Cell\n    right: Cell\n\nfn mutate(a: mut Int, b: mut Int):\n    a = 11\n    b = 22\n\nfn main():\n    var pair = Pair(Cell(1), Cell(2))\n    mutate(pair.left.value, pair.right.value)\n    print(pair.right.value)\n",
    );
}

#[test]
fn rejects_call_argument_mode_changed_after_lowering() {
    let source = "fn update(value: mut Int):\n    value = 2\n\nfn main():\n    var value = 1\n    update(value)\n";
    let (program, types, ownership, mut frontend) = analyzed(source);
    let main = frontend
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("función main");
    let call = main
        .expressions
        .iter_mut()
        .find(|expression| matches!(expression.kind, FrontendExpressionKind::Call { .. }))
        .expect("llamada");
    let FrontendExpressionKind::Call { argument_modes, .. } = &mut call.kind else {
        unreachable!();
    };
    argument_modes[0] = ParamMode::Read;

    let errors = verify(&program, &types, &ownership, main)
        .expect_err("el cambio de modo de ownership debe rechazarse");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("modo del argumento")));
}

#[test]
fn rejects_try_propagation_when_its_checked_from_conversion_is_removed() {
    let source = "struct DbError:\n    code: Int\n\nstruct ApiError:\n    source: DbError\n\nfn read() -> Result[Int, DbError]:\n    return Err(DbError(1))\n\nfn request() -> Result[Int, ApiError]:\n    value = read()?\n    return Ok(value)\n\nimpl From[DbError] for ApiError:\n    fn from(error: own DbError) -> ApiError:\n        return ApiError(error)\n";
    let (_, _, _, mut frontend) = analyzed(source);
    assert!(!frontend.from_conversions.is_empty());
    frontend.from_conversions.clear();

    let errors = crate::verified_ir::verify_frontend(&frontend)
        .expect_err("la propagación debe conservar la conversión From comprobada");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("CFG de ownership")));
}
