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

#[path = "tests_basic.rs"]
mod tests_basic;
#[path = "tests_external.rs"]
mod tests_external;
#[path = "tests_structures.rs"]
mod tests_structures;
#[path = "tests_views.rs"]
mod tests_views;
