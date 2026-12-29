fn errores(src: &str) -> Vec<String> {
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let programa = Parser::new(tokens).parse_program().expect("parser");
    check_program(&programa)
        .into_iter()
        .map(|e| e.msg)
        .collect()
}

fn contiene(errs: &[String], trozo: &str) -> bool {
    errs.iter().any(|e| e.contains(trozo))
}

const CONSUMIR: &str = "fn consumir(b: own Buffer):\n    return\n\n";

fn completos(src: &str) -> Vec<CheckError> {
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let programa = Parser::new(tokens).parse_program().expect("parser");
    check_program(&programa)
}
