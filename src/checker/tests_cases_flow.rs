#[test]
fn los_prestamos_se_liberan_despues_del_ultimo_uso() {
    let src = "fn f(a: Buffer):\n    print(a)\n    print(1)\n";
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    let body = match &program.items[0] {
        Item::Fn(f) => f.body.as_ref().expect("body"),
        _ => panic!("función"),
    };
    let (_, facts) = crate::typeck::analyze(&program);
    let mut checker = Checker::new(&program, facts);
    checker.cur_fn = "f".into();
    compute_live_after(body, &HashSet::new(), &mut checker.live_after);
    let mut env = Env::default();
    env.loans.push(Loan {
        place: PlacePath {
            root: "a".into(),
            projections: vec![],
        },
        kind: LoanKind::Shared,
        holder: Some("a".into()),
    });
    checker.block(body, &mut env);
    assert!(
        env.loans.is_empty(),
        "el préstamo debe terminar tras print(a)"
    );
}

#[test]
fn el_ultimo_uso_se_calcula_a_traves_de_ramas() {
    let src = "fn f(a: Buffer, c: Bool):\n    if c:\n        print(a)\n    print(a)\n";
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    let body = match &program.items[0] {
        Item::Fn(f) => f.body.as_ref().expect("body"),
        _ => panic!("función"),
    };
    let mut after = HashMap::new();
    compute_live_after(body, &HashSet::new(), &mut after);
    let if_line = body[0].line;
    assert!(
        after[&if_line].contains("a"),
        "el uso posterior a la rama mantiene vivo el préstamo"
    );
    let branch_body = match &body[0].kind {
        StmtKind::If { branches, .. } => &branches[0].1,
        _ => panic!("if"),
    };
    assert!(after[&branch_body[0].line].contains("a"));
}

#[test]
fn bucle_se_analiza_hasta_estabilizar_estado_maybe_moved() {
    let src = format!(
            "{}fn f(c: Bool, d: Bool):\n    x = Buffer(1)\n    while c:\n        if d:\n            consumir(x)\n",
            CONSUMIR
        );
    let e = errores(&src);
    assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
}

#[test]
fn un_prestamo_activo_bloquea_acceso_mutable_solapado() {
    let src = "fn f(data: Buffer):\n    return\n";
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    let (_, facts) = crate::typeck::analyze(&program);
    let mut checker = Checker::new(&program, facts);
    checker.cur_fn = "f".into();
    let env = Env {
        vars: HashMap::new(),
        loans: vec![Loan {
            place: PlacePath {
                root: "data".into(),
                projections: vec![],
            },
            kind: LoanKind::Shared,
            holder: Some("vista".into()),
        }],
        callables: HashMap::new(),
        places: HashMap::new(),
    };
    checker.check_active_loan_access(&Expr::Name("data".into()), Access::Mut, &env);
    assert!(
        checker
            .errors
            .iter()
            .any(|e| e.msg.contains("préstamo compartido")),
        "{:?}",
        checker.errors
    );
}

#[test]
fn vista_rust_from_param_conserva_prestamo_hasta_el_ultimo_uso() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
fn main():
    var text = "Vega"
    view = rust_math.prefix(text)
    rust_math.append(mut text)
    print(view)
"#;
    let errors = errores(source);
    assert!(contiene(&errors, "préstamo compartido"), "{:?}", errors);
}

#[test]
fn vista_rust_from_param_libera_prestamo_tras_el_ultimo_uso() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
fn main():
    var text = "Vega"
    view = rust_math.prefix(text)
    print(view)
    rust_math.append(mut text)
"#;
    let errors = errores(source);
    assert!(errors.is_empty(), "{:?}", errors);
}
use super::super::liveness::compute_live_after;
use super::support::{contiene, errores, CONSUMIR};
use super::{
    Access, Checker, Env, Expr, HashMap, HashSet, Lexer, Loan, LoanKind, Parser, PlacePath,
};
use crate::ast::{Item, StmtKind};
