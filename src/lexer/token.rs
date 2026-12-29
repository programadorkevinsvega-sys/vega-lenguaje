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
        write!(
            f,
            "error léxico en {}:{}: {}",
            self.line, self.col, self.msg
        )
    }
}

impl std::error::Error for LexError {}

pub(super) fn keyword(s: &str) -> Option<TokenKind> {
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
