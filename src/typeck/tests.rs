use super::*;
use crate::lexer::Lexer;
use crate::parser::Parser;

fn tipos(src: &str) -> Vec<String> {
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let programa = Parser::new(tokens).parse_program().expect("parser");
    check_types(&programa).into_iter().map(|e| e.msg).collect()
}

fn contiene(errs: &[String], trozo: &str) -> bool {
    errs.iter().any(|e| e.contains(trozo))
}

include!("tests_views.rs");
include!("tests_basic.rs");
include!("tests_structures.rs");
include!("tests_external.rs");
