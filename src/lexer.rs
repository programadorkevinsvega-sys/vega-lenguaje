//! Lexer del lenguaje (v0). Sin dependencias.
//!
//! - Indentación con espacios (se rechazan tabuladores); cualquier ancho
//!   consistente por nivel. Genera Indent/Dedent con una pila de niveles.
//! - Dentro de (), [] y {} los saltos de línea se ignoran.
//! - Comentarios con `#`.
//! - `from` NO es palabra reservada aquí: es un identificador y el parser
//!   lo trata como contextual (`-> tipo from s`), así `fn from(...)` funciona.

mod indentation;
mod scanner;
mod token;
use token::keyword;
pub(crate) use token::{LexError, Token, TokenKind};

pub(crate) struct Lexer {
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
    pub(crate) fn new(src: &str) -> Self {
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

    pub(crate) fn tokenize(mut self) -> Result<Vec<Token>, LexError> {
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
}

#[cfg(test)]
#[path = "lexer/tests.rs"]
mod tests;
