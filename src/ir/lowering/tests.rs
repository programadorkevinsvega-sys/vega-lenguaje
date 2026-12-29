use crate::ast::Program;
use crate::ir::{lower, ScalarType};
use crate::{lexer::Lexer, parser::Parser};

fn parse(source: &str) -> Program {
    let tokens = Lexer::new(source).tokenize().unwrap();
    Parser::new(tokens).parse_program().unwrap()
}

#[test]
fn lowera_funciones_y_control_escalar() {
    let program = parse("fn add(a: Int, b: Int) -> Int:\n    return a + b\n\nfn main() -> Int:\n    var n = add(20, 22)\n    if n == 42:\n        print(n)\n    else:\n        print(0)\n    return 0\n");
    let ir = lower(&program).unwrap();
    assert_eq!(ir.functions.len(), 2);
    assert_eq!(
        ir.functions[0].params,
        vec![ScalarType::Int, ScalarType::Int]
    );
}

#[test]
fn rechaza_tipos_propietarios_y_ffi_sin_degradarlos() {
    let program = parse("fn main():\n    var text = \"no es un entero\"\n    print(text)\n");
    assert!(lower(&program)
        .unwrap_err()
        .iter()
        .any(|error| error.contains("String")));
}

#[test]
fn rechaza_division_hasta_definir_su_semantica() {
    let program = parse("fn main() -> Int:\n    return 4 / 2\n");
    assert!(lower(&program)
        .unwrap_err()
        .iter()
        .any(|error| error.contains("división por cero")));
}
