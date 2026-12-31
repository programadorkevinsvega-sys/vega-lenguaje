//! Parser de descenso recursivo (v0). Convierte tokens en el AST de `ast.rs`.
//!
//! Desviaciones menores respecto a la gramática escrita (a propósito):
//! - Los tipos aceptan rutas con punto: `db.Conn`.
//! - Los atributos de variantes de enum van en la misma línea: `@from Db(E)`.
//! - Se permite coma final en llamadas, listas, mapas y parámetros.
//! - `from` es contextual: solo después del tipo de retorno (`-> str from s`).

use std::fmt;

use crate::ast::*;
use crate::lexer::{Token, TokenKind as K};

mod expressions;
mod extern_items;
mod items;
mod nominal_types;
mod patterns;
mod signatures;
mod statements;

#[derive(Debug)]
pub(crate) struct ParseError {
    pub(crate) msg: String,
    pub(crate) line: usize,
    pub(crate) col: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "error de sintaxis en {}:{}: {}",
            self.line, self.col, self.msg
        )
    }
}

impl std::error::Error for ParseError {}

type PResult<T> = Result<T, ParseError>;

pub(crate) struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub(crate) fn new(mut tokens: Vec<Token>) -> Self {
        if tokens.is_empty() {
            tokens.push(Token {
                kind: K::Eof,
                line: 1,
                col: 1,
            });
        }
        Parser { tokens, pos: 0 }
    }

    pub(crate) fn parse_program(&mut self) -> PResult<Program> {
        let mut items = Vec::new();
        while !self.check(&K::Eof) {
            items.push(self.item()?);
        }
        Ok(Program { items })
    }

    // ---------- utilidades ----------

    pub(super) fn peek(&self) -> &K {
        &self.tokens[self.pos].kind
    }

    pub(super) fn peek_at(&self, n: usize) -> &K {
        let i = (self.pos + n).min(self.tokens.len() - 1);
        &self.tokens[i].kind
    }

    pub(super) fn advance(&mut self) {
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
    }

    pub(super) fn check(&self, kind: &K) -> bool {
        self.peek() == kind
    }

    pub(super) fn eat(&mut self, kind: &K) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    pub(super) fn error<T>(&self, msg: impl Into<String>) -> PResult<T> {
        let t = &self.tokens[self.pos];
        Err(ParseError {
            msg: msg.into(),
            line: t.line,
            col: t.col,
        })
    }

    pub(super) fn expect(&mut self, kind: &K, what: &str) -> PResult<()> {
        if self.check(kind) {
            self.advance();
            Ok(())
        } else {
            let found = self.peek().clone();
            self.error(format!("se esperaba {}, pero llegó {:?}", what, found))
        }
    }

    pub(super) fn expect_ident(&mut self) -> PResult<String> {
        match self.peek().clone() {
            K::Ident(s) => {
                self.advance();
                Ok(s)
            }
            other => self.error(format!(
                "se esperaba un identificador, pero llegó {:?}",
                other
            )),
        }
    }

    pub(super) fn no_attrs(&self, attrs: &[Attr]) -> PResult<()> {
        if attrs.is_empty() {
            Ok(())
        } else {
            self.error("los atributos no se permiten aquí")
        }
    }
}

fn binary(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
    Expr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}

/// Un "lugar" asignable: nombre, o campo/índice cuya base es un lugar.
fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Name(_) => true,
        Expr::Field { obj, .. } => is_place(obj),
        Expr::Index { obj, .. } => is_place(obj),
        _ => false,
    }
}

#[cfg(test)]
#[path = "parser/tests.rs"]
mod tests;
