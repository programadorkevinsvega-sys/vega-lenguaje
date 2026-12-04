//! Lexer del lenguaje (v0). Sin dependencias.
//!
//! - Indentación con espacios (se rechazan tabuladores); cualquier ancho
//!   consistente por nivel. Genera Indent/Dedent con una pila de niveles.
//! - Dentro de (), [] y {} los saltos de línea se ignoran.
//! - Comentarios con `#`.
//! - `from` NO es palabra reservada aquí: es un identificador y el parser
//!   lo trata como contextual (`-> tipo from s`), así `fn from(...)` funciona.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Palabras reservadas
    Fn,
    Struct,
    Enum,
    Trait,
    Impl,
    Import,
    If,
    Elif,
    Else,
    While,
    For,
    In,
    Match,
    Return,
    Break,
    Continue,
    Async,
    Await,
    Var,
    Mut,
    Own,
    SelfKw,
    And,
    Or,
    Not,
    True,
    False,
    // Identificadores y literales
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    // Símbolos
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    Question,
    At,
    Pipe,
    Arrow,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    // Estructura
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug)]
pub struct LexError {
    pub msg: String,
    pub line: usize,
    pub col: usize,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "error léxico en {}:{}: {}", self.line, self.col, self.msg)
    }
}

impl std::error::Error for LexError {}

fn keyword(s: &str) -> Option<TokenKind> {
    use TokenKind as K;
    Some(match s {
        "fn" => K::Fn,
        "struct" => K::Struct,
        "enum" => K::Enum,
        "trait" => K::Trait,
        "impl" => K::Impl,
        "import" => K::Import,
        "if" => K::If,
        "elif" => K::Elif,
        "else" => K::Else,
        "while" => K::While,
        "for" => K::For,
        "in" => K::In,
        "match" => K::Match,
        "return" => K::Return,
        "break" => K::Break,
        "continue" => K::Continue,
        "async" => K::Async,
        "await" => K::Await,
        "var" => K::Var,
        "mut" => K::Mut,
        "own" => K::Own,
        "self" => K::SelfKw,
        "and" => K::And,
        "or" => K::Or,
        "not" => K::Not,
        "true" => K::True,
        "false" => K::False,
        _ => return None,
    })
}

pub struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
    indents: Vec<usize>,
    depth: usize,
    at_line_start: bool,
    tokens: Vec<Token>,
}

impl Lexer {
    pub fn new(src: &str) -> Self {
        Lexer {
            chars: src.chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
            indents: vec![0],
            depth: 0,
            at_line_start: true,
            tokens: Vec::new(),
        }
    }

    pub fn tokenize(mut self) -> Result<Vec<Token>, LexError> {
        loop {
            if self.at_line_start && self.depth == 0 && !self.handle_indentation()? {
                break; // fin de archivo
            }
            let c = match self.peek() {
                Some(c) => c,
                None => break,
            };
            self.lex_token(c)?;
        }

        let (line, col) = (self.line, self.col);
        if self.depth > 0 {
            return self.err("paréntesis, corchete o llave sin cerrar");
        }
        let needs_newline = matches!(self.tokens.last(), Some(t) if t.kind != TokenKind::Newline);
        if needs_newline {
            self.push(TokenKind::Newline, line, col);
        }
        while self.indents.len() > 1 {
            self.indents.pop();
            self.push(TokenKind::Dedent, line, col);
        }
        self.push(TokenKind::Eof, line, col);
        Ok(self.tokens)
    }

    // ---------- utilidades ----------

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.chars.get(self.pos + n).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn err<T>(&self, msg: &str) -> Result<T, LexError> {
        Err(LexError {
            msg: msg.to_string(),
            line: self.line,
            col: self.col,
        })
    }

    fn push(&mut self, kind: TokenKind, line: usize, col: usize) {
        self.tokens.push(Token { kind, line, col });
    }

    // ---------- indentación ----------

    /// Procesa el inicio de una línea lógica. Salta líneas vacías y de solo
    /// comentario. Devuelve false si llegó al fin del archivo.
    fn handle_indentation(&mut self) -> Result<bool, LexError> {
        loop {
            let mut width = 0;
            while let Some(c) = self.peek() {
                match c {
                    ' ' => {
                        width += 1;
                        self.advance();
                    }
                    '\t' => return self.err("tabuladores no permitidos; usa espacios"),
                    _ => break,
                }
            }
            match self.peek() {
                None => return Ok(false),
                Some('\n') | Some('\r') => {
                    self.advance();
                }
                Some('#') => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.advance();
                    }
                }
                Some(_) => {
                    let (line, col) = (self.line, self.col);
                    let top = *self.indents.last().unwrap();
                    if width > top {
                        self.indents.push(width);
                        self.push(TokenKind::Indent, line, col);
                    } else if width < top {
                        while *self.indents.last().unwrap() > width {
                            self.indents.pop();
                            self.push(TokenKind::Dedent, line, col);
                        }
                        if *self.indents.last().unwrap() != width {
                            return self.err("indentación inconsistente");
                        }
                    }
                    self.at_line_start = false;
                    return Ok(true);
                }
            }
        }
    }

    // ---------- tokens ----------

    fn lex_token(&mut self, c: char) -> Result<(), LexError> {
        use TokenKind as K;
        let (line, col) = (self.line, self.col);
        match c {
            ' ' | '\t' | '\r' => {
                self.advance();
            }
            '#' => {
                while let Some(c) = self.peek() {
                    if c == '\n' {
                        break;
                    }
                    self.advance();
                }
            }
            '\n' => {
                self.advance();
                if self.depth == 0 {
                    let needs = matches!(self.tokens.last(), Some(t) if t.kind != K::Newline);
                    if needs {
                        self.push(K::Newline, line, col);
                    }
                    self.at_line_start = true;
                }
            }
            '"' => self.string(line, col)?,
            '0'..='9' => self.number(line, col)?,
            '(' => self.open(K::LParen, line, col),
            '[' => self.open(K::LBracket, line, col),
            '{' => self.open(K::LBrace, line, col),
            ')' => self.close(K::RParen, line, col)?,
            ']' => self.close(K::RBracket, line, col)?,
            '}' => self.close(K::RBrace, line, col)?,
            ',' => self.single(K::Comma, line, col),
            ':' => self.single(K::Colon, line, col),
            '.' => self.single(K::Dot, line, col),
            '?' => self.single(K::Question, line, col),
            '@' => self.single(K::At, line, col),
            '|' => self.single(K::Pipe, line, col),
            '+' => self.single(K::Plus, line, col),
            '*' => self.single(K::Star, line, col),
            '/' => self.single(K::Slash, line, col),
            '%' => self.single(K::Percent, line, col),
            '-' => self.pair('>', K::Arrow, K::Minus, line, col),
            '=' => self.pair('=', K::EqEq, K::Eq, line, col),
            '<' => self.pair('=', K::Le, K::Lt, line, col),
            '>' => self.pair('=', K::Ge, K::Gt, line, col),
            '!' => {
                self.advance();
                if self.peek() == Some('=') {
                    self.advance();
                    self.push(K::NotEq, line, col);
                } else {
                    return self.err("'!' solo es válido como '!='; usa 'not'");
                }
            }
            c if c.is_alphabetic() || c == '_' => self.ident(line, col),
            other => return self.err(&format!("carácter inesperado '{}'", other)),
        }
        Ok(())
    }

    fn single(&mut self, kind: TokenKind, line: usize, col: usize) {
        self.advance();
        self.push(kind, line, col);
    }

    fn open(&mut self, kind: TokenKind, line: usize, col: usize) {
        self.depth += 1;
        self.single(kind, line, col);
    }

    fn close(&mut self, kind: TokenKind, line: usize, col: usize) -> Result<(), LexError> {
        if self.depth == 0 {
            return self.err("cierre sin apertura");
        }
        self.depth -= 1;
        self.single(kind, line, col);
        Ok(())
    }

    fn pair(&mut self, second: char, two: TokenKind, one: TokenKind, line: usize, col: usize) {
        self.advance();
        if self.peek() == Some(second) {
            self.advance();
            self.push(two, line, col);
        } else {
            self.push(one, line, col);
        }
    }

    fn ident(&mut self, line: usize, col: usize) {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' {
                s.push(c);
                self.advance();
            } else {
                break;
            }
        }
        let kind = match keyword(&s) {
            Some(k) => k,
            None => TokenKind::Ident(s),
        };
        self.push(kind, line, col);
    }

    fn number(&mut self, line: usize, col: usize) -> Result<(), LexError> {
        let mut text = String::new();
        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                text.push(c);
                self.advance();
            } else if c == '_' {
                self.advance();
            } else if c == '.'
                && !is_float
                && self.peek_at(1).map_or(false, |d| d.is_ascii_digit())
            {
                is_float = true;
                text.push(c);
                self.advance();
            } else {
                break;
            }
        }
        if is_float {
            match text.parse::<f64>() {
                Ok(v) => self.push(TokenKind::Float(v), line, col),
                Err(_) => return self.err("número flotante inválido"),
            }
        } else {
            match text.parse::<i64>() {
                Ok(v) => self.push(TokenKind::Int(v), line, col),
                Err(_) => return self.err("entero fuera de rango"),
            }
        }
        Ok(())
    }

    fn string(&mut self, line: usize, col: usize) -> Result<(), LexError> {
        self.advance(); // comilla inicial
        let mut s = String::new();
        loop {
            match self.advance() {
                None | Some('\n') => {
                    return Err(LexError {
                        msg: "string sin cerrar".to_string(),
                        line,
                        col,
                    })
                }
                Some('"') => break,
                Some('\\') => match self.advance() {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some('r') => s.push('\r'),
                    Some('0') => s.push('\0'),
                    Some('"') => s.push('"'),
                    Some('\\') => s.push('\\'),
                    _ => return self.err("secuencia de escape desconocida"),
                },
                Some(c) => s.push(c),
            }
        }
        self.push(TokenKind::Str(s), line, col);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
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
}
