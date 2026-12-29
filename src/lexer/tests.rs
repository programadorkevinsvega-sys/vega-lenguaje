use super::*;
use TokenKind as T;

fn kinds(src: &str) -> Vec<TokenKind> {
    Lexer::new(src)
        .tokenize()
        .unwrap()
        .into_iter()
        .map(|t| t.kind)
        .collect()
}

fn id(s: &str) -> TokenKind {
    T::Ident(s.to_string())
}

#[test]
fn funcion_simple_con_indent_y_dedent() {
    assert_eq!(
        kinds("fn f():\n    return 1\n"),
        vec![
            T::Fn,
            id("f"),
            T::LParen,
            T::RParen,
            T::Colon,
            T::Newline,
            T::Indent,
            T::Return,
            T::Int(1),
            T::Newline,
            T::Dedent,
            T::Eof
        ]
    );
}

#[test]
fn varios_dedent_seguidos() {
    assert_eq!(
        kinds("if a:\n    if b:\n        x\ny\n"),
        vec![
            T::If,
            id("a"),
            T::Colon,
            T::Newline,
            T::Indent,
            T::If,
            id("b"),
            T::Colon,
            T::Newline,
            T::Indent,
            id("x"),
            T::Newline,
            T::Dedent,
            T::Dedent,
            id("y"),
            T::Newline,
            T::Eof
        ]
    );
}

#[test]
fn lineas_vacias_y_comentarios_se_ignoran() {
    assert_eq!(
        kinds("x = 1\n\n# hola\ny = 2 # fin\n"),
        vec![
            id("x"),
            T::Eq,
            T::Int(1),
            T::Newline,
            id("y"),
            T::Eq,
            T::Int(2),
            T::Newline,
            T::Eof
        ]
    );
}

#[test]
fn saltos_de_linea_dentro_de_parentesis_se_ignoran() {
    assert_eq!(
        kinds("f(1,\n  2)\n"),
        vec![
            id("f"),
            T::LParen,
            T::Int(1),
            T::Comma,
            T::Int(2),
            T::RParen,
            T::Newline,
            T::Eof
        ]
    );
}

#[test]
fn operadores_de_uno_y_dos_caracteres() {
    assert_eq!(
        kinds("a -> b == c != d <= e >= f < g > h?\n"),
        vec![
            id("a"),
            T::Arrow,
            id("b"),
            T::EqEq,
            id("c"),
            T::NotEq,
            id("d"),
            T::Le,
            id("e"),
            T::Ge,
            id("f"),
            T::Lt,
            id("g"),
            T::Gt,
            id("h"),
            T::Question,
            T::Newline,
            T::Eof
        ]
    );
}

#[test]
fn numeros() {
    assert_eq!(
        kinds("1_000 2.5 5.foo\n"),
        vec![
            T::Int(1000),
            T::Float(2.5),
            T::Int(5),
            T::Dot,
            id("foo"),
            T::Newline,
            T::Eof
        ]
    );
}

#[test]
fn strings_con_escapes() {
    assert_eq!(
        kinds("\"a\\nb\"\n"),
        vec![T::Str("a\nb".to_string()), T::Newline, T::Eof]
    );
}

#[test]
fn from_es_identificador_contextual() {
    assert_eq!(
        kinds("fn from(e: E)\n"),
        vec![
            T::Fn,
            id("from"),
            T::LParen,
            id("e"),
            T::Colon,
            id("E"),
            T::RParen,
            T::Newline,
            T::Eof
        ]
    );
}

#[test]
fn indentacion_inconsistente_es_error() {
    assert!(Lexer::new("if a:\n        x\n    y\n").tokenize().is_err());
}

#[test]
fn tabuladores_son_error() {
    assert!(Lexer::new("if a:\n\tx\n").tokenize().is_err());
}

#[test]
fn string_sin_cerrar_es_error() {
    assert!(Lexer::new("x = \"hola\n").tokenize().is_err());
}

#[test]
fn parentesis_sin_cerrar_es_error() {
    assert!(Lexer::new("f(1, 2\n").tokenize().is_err());
}
