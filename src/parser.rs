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

#[derive(Debug)]
pub struct ParseError {
    pub msg: String,
    pub line: usize,
    pub col: usize,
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

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(mut tokens: Vec<Token>) -> Self {
        if tokens.is_empty() {
            tokens.push(Token {
                kind: K::Eof,
                line: 1,
                col: 1,
            });
        }
        Parser { tokens, pos: 0 }
    }

    pub fn parse_program(&mut self) -> PResult<Program> {
        let mut items = Vec::new();
        while !self.check(&K::Eof) {
            items.push(self.item()?);
        }
        Ok(Program { items })
    }

    // ---------- utilidades ----------

    fn peek(&self) -> &K {
        &self.tokens[self.pos].kind
    }

    fn peek_at(&self, n: usize) -> &K {
        let i = (self.pos + n).min(self.tokens.len() - 1);
        &self.tokens[i].kind
    }

    fn advance(&mut self) {
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
    }

    fn check(&self, kind: &K) -> bool {
        self.peek() == kind
    }

    fn eat(&mut self, kind: &K) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn error<T>(&self, msg: impl Into<String>) -> PResult<T> {
        let t = &self.tokens[self.pos];
        Err(ParseError {
            msg: msg.into(),
            line: t.line,
            col: t.col,
        })
    }

    fn expect(&mut self, kind: &K, what: &str) -> PResult<()> {
        if self.check(kind) {
            self.advance();
            Ok(())
        } else {
            let found = self.peek().clone();
            self.error(format!("se esperaba {}, pero llegó {:?}", what, found))
        }
    }

    fn expect_ident(&mut self) -> PResult<String> {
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

    fn no_attrs(&self, attrs: &[Attr]) -> PResult<()> {
        if attrs.is_empty() {
            Ok(())
        } else {
            self.error("los atributos no se permiten aquí")
        }
    }

    // ---------- declaraciones ----------

    fn item(&mut self) -> PResult<Item> {
        let attrs = self.attrs(true)?;
        match self.peek().clone() {
            K::Import => {
                self.no_attrs(&attrs)?;
                self.advance();
                let mut path = vec![self.expect_ident()?];
                while self.eat(&K::Dot) {
                    path.push(self.expect_ident()?);
                }
                self.expect(&K::Newline, "salto de línea tras el import")?;
                Ok(Item::Import(path))
            }
            K::Fn | K::Async => Ok(Item::Fn(self.fn_decl(attrs, true, false)?)),
            K::Ident(ref s) if s == "extern" => {
                self.no_attrs(&attrs)?;
                self.extern_decl()
            },
            K::Struct => self.struct_decl(attrs),
            K::Enum => self.enum_decl(attrs),
            K::Trait => {
                self.no_attrs(&attrs)?;
                self.trait_decl()
            }
            K::Impl => {
                self.no_attrs(&attrs)?;
                self.impl_decl()
            }
            other => self.error(format!(
                "se esperaba una declaración (fn, struct, enum, trait, impl o import), pero llegó {:?}",
                other
            )),
        }
    }

    /// Atributos `@nombre` o `@nombre(a, b)`. Si `newline`, cada uno termina
    /// en salto de línea; si no (variantes de enum), van en la misma línea.
    fn attrs(&mut self, newline: bool) -> PResult<Vec<Attr>> {
        let mut attrs = Vec::new();
        while self.eat(&K::At) {
            let name = self.expect_ident()?;
            let mut args = Vec::new();
            if self.eat(&K::LParen) {
                while !self.check(&K::RParen) {
                    args.push(self.expect_ident()?);
                    if !self.eat(&K::Comma) {
                        break;
                    }
                }
                self.expect(&K::RParen, "')'")?;
            }
            if newline {
                self.expect(&K::Newline, "salto de línea tras el atributo")?;
            }
            attrs.push(Attr { name, args });
        }
        Ok(attrs)
    }

    fn generics_opt(&mut self) -> PResult<Vec<GenericParam>> {
        let mut v = Vec::new();
        if self.eat(&K::LBracket) {
            loop {
                let name = self.expect_ident()?;
                let mut bounds = Vec::new();
                if self.eat(&K::Colon) {
                    loop {
                        bounds.push(self.type_ref()?);
                        if !self.eat(&K::Plus) {
                            break;
                        }
                    }
                }
                v.push(GenericParam { name, bounds });
                if !self.eat(&K::Comma) {
                    break;
                }
            }
            self.expect(&K::RBracket, "']'")?;
        }
        Ok(v)
    }

    fn type_ref(&mut self) -> PResult<TypeRef> {
        let mut name = self.expect_ident()?;
        while self.eat(&K::Dot) {
            name.push('.');
            let part = self.expect_ident()?;
            name.push_str(&part);
        }
        let mut args = Vec::new();
        if self.eat(&K::LBracket) {
            loop {
                args.push(self.type_ref()?);
                if !self.eat(&K::Comma) {
                    break;
                }
            }
            self.expect(&K::RBracket, "']'")?;
        }
        Ok(TypeRef { name, args })
    }

    fn fn_decl(
        &mut self,
        attrs: Vec<Attr>,
        require_body: bool,
        allow_typed_self: bool,
    ) -> PResult<FnDecl> {
        let is_async = self.eat(&K::Async);
        self.expect(&K::Fn, "'fn'")?;
        let name = self.expect_ident()?;
        let generics = self.generics_opt()?;
        self.expect(&K::LParen, "'('")?;
        let params = self.params(allow_typed_self)?;

        let mut ret = None;
        let mut from = None;
        if self.eat(&K::Arrow) {
            ret = Some(self.type_ref()?);
            if matches!(self.peek(), K::Ident(s) if s == "from") {
                self.advance();
                let origin = if self.eat(&K::SelfKw) {
                    "self".to_string()
                } else {
                    self.expect_ident()?
                };
                from = Some(origin);
            }
        }

        let body = if self.check(&K::Colon) {
            self.advance();
            Some(self.block()?)
        } else if require_body {
            return self.error("se esperaba ':' y el cuerpo de la función");
        } else {
            self.expect(&K::Newline, "salto de línea tras la firma")?;
            None
        };

        Ok(FnDecl {
            attrs,
            is_async,
            name,
            generics,
            params,
            ret,
            from,
            body,
        })
    }

    /// Los parámetros usan read por defecto, pero aceptan los tres modos explícitos.
    /// read es contextual para no convertirlo en palabra reservada global.
    fn param_mode(&mut self) -> Mode {
        if self.eat(&K::Mut) {
            Mode::Mut
        } else if self.eat(&K::Own) {
            Mode::Own
        } else if matches!(self.peek(), K::Ident(name) if name == "read") {
            self.advance();
            Mode::Read
        } else {
            Mode::Read
        }
    }

    /// Lee los parámetros y consume el `)` final.
    fn params(&mut self, allow_typed_self: bool) -> PResult<Vec<Param>> {
        let mut params = Vec::new();
        while !self.check(&K::RParen) {
            if allow_typed_self && self.check(&K::SelfKw) && self.peek_at(1) == &K::Colon {
                self.advance(); // self
                self.advance(); // :
                let mode = self.param_mode();
                let ty = Some(self.type_ref()?);
                params.push(Param {
                    name: "self".to_string(),
                    mode,
                    ty,
                });
            } else {
                let self_mode = match (self.peek(), self.peek_at(1)) {
                    (K::Mut, K::SelfKw) => Some(Mode::Mut),
                    (K::Own, K::SelfKw) => Some(Mode::Own),
                    (K::SelfKw, _) => Some(Mode::Read),
                    _ => None,
                };
                if let Some(mode) = self.self_mode_advance(self_mode) {
                    params.push(Param {
                        name: "self".to_string(),
                        mode,
                        ty: None,
                    });
                } else {
                    let name = self.expect_ident()?;
                    self.expect(&K::Colon, "':' después del nombre del parámetro")?;
                    let mode = self.param_mode();
                    let ty = Some(self.type_ref()?);
                    params.push(Param { name, mode, ty });
                }
            }
            if !self.eat(&K::Comma) {
                break;
            }
        }
        self.expect(&K::RParen, "')'")?;
        Ok(params)
    }

    /// Si es un `self` (con o sin modo), consume sus tokens y devuelve el modo.
    fn self_mode_advance(&mut self, mode: Option<Mode>) -> Option<Mode> {
        let mode = mode?;
        if mode != Mode::Read {
            self.advance(); // mut / own
        }
        self.advance(); // self
        Some(mode)
    }

    /// `extern modulo:` conserva el ABI C histórico. La forma explícita
    /// `extern "Rust" modulo:` selecciona el ABI nativo Rust.
    fn extern_decl(&mut self) -> PResult<Item> {
        self.advance(); // extern (identificador contextual)
        let abi = match self.peek().clone() {
            K::Str(name) => {
                self.advance();
                match name.as_str() {
                    "C" => ExternAbi::C,
                    "Rust" => ExternAbi::Rust,
                    other => {
                        return self.error(format!(
                        "ABI externo no soportado `{}`; los valores admitidos son \"C\" y \"Rust\"",
                        other
                    ))
                    }
                }
            }
            _ => ExternAbi::C,
        };
        let mut module = self.expect_ident()?;
        while self.eat(&K::Dot) {
            module.push('.');
            module.push_str(&self.expect_ident()?);
        }
        self.expect(&K::Colon, "`:` después del módulo externo")?;
        self.expect(&K::Newline, "salto de línea después del módulo externo")?;
        self.expect(&K::Indent, "bloque indentado de contratos externos")?;

        let mut types = Vec::new();
        let mut functions = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            if matches!(self.peek(), K::Ident(s) if s == "type") {
                self.advance();
                let name = self.expect_ident()?;
                let mut fields = Vec::new();
                if self.eat(&K::Colon) {
                    self.expect(&K::Newline, "salto de línea antes de los campos externos")?;
                    self.expect(&K::Indent, "bloque indentado de campos externos")?;
                    while !self.check(&K::Dedent) && !self.check(&K::Eof) {
                        let field_name = self.expect_ident()?;
                        self.expect(&K::Colon, "`:` después del campo externo")?;
                        let ty = self.type_ref()?;
                        self.expect(&K::Newline, "salto de línea después del campo externo")?;
                        fields.push(Field {
                            name: field_name,
                            ty,
                        });
                    }
                    self.expect(&K::Dedent, "fin de los campos externos")?;
                } else {
                    self.expect(&K::Newline, "salto de línea después del tipo externo")?;
                }
                if types.iter().any(|t: &ExternType| t.name == name) {
                    return self
                        .error(format!("tipo externo duplicado `{}` en `{}`", name, module));
                }
                types.push(ExternType { name, fields });
                continue;
            }

            let attrs = self.attrs(true)?;
            if !self.check(&K::Fn) && !self.check(&K::Async) {
                return self
                    .error("un bloque extern solo admite declaraciones `type` y firmas `fn`");
            }
            let f = self.fn_decl(attrs, false, true)?;
            if f.ret.is_none() {
                return self.error(format!(
                    "el contrato externo `{}` debe declarar su tipo de retorno con `->`",
                    f.name
                ));
            }
            let self_positions: Vec<usize> = f
                .params
                .iter()
                .enumerate()
                .filter_map(|(i, p)| (p.name == "self").then_some(i))
                .collect();
            if self_positions.len() > 1 || self_positions.first().is_some_and(|i| *i != 0) {
                return self.error(format!(
                    "el receptor `self` del contrato externo `{}` debe aparecer una sola vez y como primer parámetro",
                    f.name
                ));
            }
            if let Some(receiver) = f.params.iter().find(|p| p.name == "self") {
                let ty = receiver.ty.as_ref().ok_or_else(|| ParseError {
                    msg: format!(
                        "el receptor `self` del contrato externo `{}` debe declarar su tipo",
                        f.name
                    ),
                    line: self.tokens[self.pos.saturating_sub(1)].line,
                    col: self.tokens[self.pos.saturating_sub(1)].col,
                })?;
                if !ty.name.starts_with(&format!("{}.", module)) {
                    return self.error(format!(
                        "el receptor del contrato `{}` debe ser un tipo declarado por el módulo `{}`",
                        f.name, module
                    ));
                }
            }
            if functions
                .iter()
                .any(|existing: &FnDecl| existing.name == f.name)
            {
                // La sobrecarga externa por nombre no se admite: impedir que
                // una llamada ambigua herede el contrato equivocado.
                return self.error(format!(
                    "función externa duplicada `{}` en `{}`",
                    f.name, module
                ));
            }
            functions.push(f);
        }
        self.expect(&K::Dedent, "fin del bloque de contratos externos")?;
        if types.is_empty() && functions.is_empty() {
            return self.error(format!(
                "el módulo externo `{}` no declara contratos",
                module
            ));
        }
        Ok(Item::Extern(ExternDecl {
            abi,
            module,
            types,
            functions,
        }))
    }

    fn struct_decl(&mut self, attrs: Vec<Attr>) -> PResult<Item> {
        self.advance(); // struct
        let name = self.expect_ident()?;
        let generics = self.generics_opt()?;
        self.expect(&K::Colon, "':'")?;
        self.expect(&K::Newline, "salto de línea")?;
        self.expect(&K::Indent, "bloque indentado de campos")?;
        let mut fields = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            let fname = self.expect_ident()?;
            self.expect(&K::Colon, "':' después del nombre del campo")?;
            let ty = self.type_ref()?;
            self.expect(&K::Newline, "salto de línea tras el campo")?;
            fields.push(Field { name: fname, ty });
        }
        self.expect(&K::Dedent, "fin del bloque")?;
        Ok(Item::Struct(StructDecl {
            attrs,
            name,
            generics,
            fields,
        }))
    }

    fn enum_decl(&mut self, attrs: Vec<Attr>) -> PResult<Item> {
        self.advance(); // enum
        let name = self.expect_ident()?;
        let generics = self.generics_opt()?;
        self.expect(&K::Colon, "':'")?;
        self.expect(&K::Newline, "salto de línea")?;
        self.expect(&K::Indent, "bloque indentado de variantes")?;
        let mut variants = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            let vattrs = self.attrs(false)?;
            let vname = self.expect_ident()?;
            let mut fields = Vec::new();
            if self.eat(&K::LParen) {
                while !self.check(&K::RParen) {
                    let named =
                        matches!(self.peek(), K::Ident(_)) && matches!(self.peek_at(1), K::Colon);
                    let fname = if named {
                        let n = self.expect_ident()?;
                        self.advance(); // ':'
                        Some(n)
                    } else {
                        None
                    };
                    let ty = self.type_ref()?;
                    fields.push(VariantField { name: fname, ty });
                    if !self.eat(&K::Comma) {
                        break;
                    }
                }
                self.expect(&K::RParen, "')'")?;
            }
            self.expect(&K::Newline, "salto de línea tras la variante")?;
            variants.push(Variant {
                attrs: vattrs,
                name: vname,
                fields,
            });
        }
        self.expect(&K::Dedent, "fin del bloque")?;
        Ok(Item::Enum(EnumDecl {
            attrs,
            name,
            generics,
            variants,
        }))
    }

    fn trait_decl(&mut self) -> PResult<Item> {
        self.advance(); // trait
        let name = self.expect_ident()?;
        let generics = self.generics_opt()?;
        self.expect(&K::Colon, "':'")?;
        self.expect(&K::Newline, "salto de línea")?;
        self.expect(&K::Indent, "bloque indentado")?;
        let mut fns = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            let attrs = self.attrs(true)?;
            fns.push(self.fn_decl(attrs, false, false)?);
        }
        self.expect(&K::Dedent, "fin del bloque")?;
        Ok(Item::Trait(TraitDecl {
            name,
            generics,
            fns,
        }))
    }

    fn impl_decl(&mut self) -> PResult<Item> {
        self.advance(); // impl
        let target = self.type_ref()?;
        let for_type = if self.eat(&K::For) {
            Some(self.type_ref()?)
        } else {
            None
        };
        self.expect(&K::Colon, "':'")?;
        self.expect(&K::Newline, "salto de línea")?;
        self.expect(&K::Indent, "bloque indentado")?;
        let mut fns = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            let attrs = self.attrs(true)?;
            fns.push(self.fn_decl(attrs, true, false)?);
        }
        self.expect(&K::Dedent, "fin del bloque")?;
        Ok(Item::Impl(ImplDecl {
            target,
            for_type,
            fns,
        }))
    }

    // ---------- sentencias ----------

    fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.expect(&K::Newline, "salto de línea antes del bloque")?;
        self.expect(&K::Indent, "bloque indentado")?;
        let mut stmts = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            stmts.push(self.statement()?);
        }
        self.expect(&K::Dedent, "fin del bloque")?;
        Ok(stmts)
    }

    fn statement(&mut self) -> PResult<Stmt> {
        let line = self.tokens[self.pos].line;
        let kind = self.statement_kind()?;
        Ok(Stmt { kind, line })
    }

    fn statement_kind(&mut self) -> PResult<StmtKind> {
        match self.peek().clone() {
            K::Return => {
                self.advance();
                let value = if self.check(&K::Newline) {
                    None
                } else {
                    Some(self.expr()?)
                };
                self.expect(&K::Newline, "salto de línea tras 'return'")?;
                Ok(StmtKind::Return(value))
            }
            K::Break => {
                self.advance();
                self.expect(&K::Newline, "salto de línea tras 'break'")?;
                Ok(StmtKind::Break)
            }
            K::Continue => {
                self.advance();
                self.expect(&K::Newline, "salto de línea tras 'continue'")?;
                Ok(StmtKind::Continue)
            }
            K::If => self.if_stmt(),
            K::While => {
                self.advance();
                let cond = self.expr()?;
                self.expect(&K::Colon, "':'")?;
                let body = self.block()?;
                Ok(StmtKind::While { cond, body })
            }
            K::For => self.for_stmt(),
            K::Match => self.match_stmt(),
            K::Var => {
                self.advance();
                let name = self.expect_ident()?;
                let ty = if self.eat(&K::Colon) {
                    Some(self.type_ref()?)
                } else {
                    None
                };
                self.expect(&K::Eq, "'=' en la declaración")?;
                let value = self.expr()?;
                self.expect(&K::Newline, "salto de línea tras la declaración")?;
                Ok(StmtKind::Let {
                    name,
                    mutable: true,
                    ty,
                    value,
                })
            }
            K::Ident(_) if matches!(self.peek_at(1), K::Colon) => {
                let name = self.expect_ident()?;
                self.advance(); // ':'
                let ty = Some(self.type_ref()?);
                self.expect(&K::Eq, "'=' en la declaración")?;
                let value = self.expr()?;
                self.expect(&K::Newline, "salto de línea tras la declaración")?;
                Ok(StmtKind::Let {
                    name,
                    mutable: false,
                    ty,
                    value,
                })
            }
            _ => {
                let e = self.expr()?;
                if self.eat(&K::Eq) {
                    if !is_place(&e) {
                        return self.error(
                            "el lado izquierdo de '=' debe ser una variable, un campo o un índice",
                        );
                    }
                    let value = self.expr()?;
                    self.expect(&K::Newline, "salto de línea tras la asignación")?;
                    return Ok(StmtKind::Assign { target: e, value });
                }
                self.expect(&K::Newline, "salto de línea al final de la expresión")?;
                Ok(StmtKind::Expr(e))
            }
        }
    }

    fn if_stmt(&mut self) -> PResult<StmtKind> {
        self.advance(); // if
        let mut branches = Vec::new();
        let cond = self.expr()?;
        self.expect(&K::Colon, "':'")?;
        let body = self.block()?;
        branches.push((cond, body));
        while self.eat(&K::Elif) {
            let cond = self.expr()?;
            self.expect(&K::Colon, "':'")?;
            let body = self.block()?;
            branches.push((cond, body));
        }
        let else_body = if self.eat(&K::Else) {
            self.expect(&K::Colon, "':'")?;
            Some(self.block()?)
        } else {
            None
        };
        Ok(StmtKind::If {
            branches,
            else_body,
        })
    }

    fn for_stmt(&mut self) -> PResult<StmtKind> {
        self.advance(); // for
        let pattern = self.pattern()?;
        self.expect(&K::In, "'in'")?;
        let mutable = self.eat(&K::Mut);
        let iter = self.expr()?;
        self.expect(&K::Colon, "':'")?;
        let body = self.block()?;
        Ok(StmtKind::For {
            pattern,
            mutable,
            iter,
            body,
        })
    }

    fn match_stmt(&mut self) -> PResult<StmtKind> {
        self.advance(); // match
        let scrutinee = self.expr()?;
        self.expect(&K::Colon, "':'")?;
        self.expect(&K::Newline, "salto de línea")?;
        self.expect(&K::Indent, "bloque indentado de brazos")?;
        let mut arms = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            let pattern = self.pattern()?;
            self.expect(&K::Arrow, "'->'")?;
            let body = if self.check(&K::Newline) {
                self.block()?
            } else {
                let line = self.tokens[self.pos].line;
                let e = self.expr()?;
                self.expect(&K::Newline, "salto de línea tras el brazo")?;
                vec![Stmt {
                    kind: StmtKind::Expr(e),
                    line,
                }]
            };
            arms.push(Arm { pattern, body });
        }
        self.expect(&K::Dedent, "fin del bloque")?;
        Ok(StmtKind::Match { scrutinee, arms })
    }

    fn pattern(&mut self) -> PResult<Pattern> {
        match self.peek().clone() {
            K::Ident(name) => {
                self.advance();
                if name == "_" {
                    return Ok(Pattern::Wildcard);
                }
                if self.eat(&K::LParen) {
                    let mut args = Vec::new();
                    while !self.check(&K::RParen) {
                        args.push(self.pattern()?);
                        if !self.eat(&K::Comma) {
                            break;
                        }
                    }
                    self.expect(&K::RParen, "')'")?;
                    Ok(Pattern::Variant { name, args })
                } else {
                    Ok(Pattern::Bind(name))
                }
            }
            K::Int(v) => {
                self.advance();
                Ok(Pattern::Lit(Literal::Int(v)))
            }
            K::Float(v) => {
                self.advance();
                Ok(Pattern::Lit(Literal::Float(v)))
            }
            K::Str(s) => {
                self.advance();
                Ok(Pattern::Lit(Literal::Str(s)))
            }
            K::True => {
                self.advance();
                Ok(Pattern::Lit(Literal::Bool(true)))
            }
            K::False => {
                self.advance();
                Ok(Pattern::Lit(Literal::Bool(false)))
            }
            K::Minus => {
                self.advance();
                match self.peek().clone() {
                    K::Int(v) => {
                        self.advance();
                        Ok(Pattern::Lit(Literal::Int(-v)))
                    }
                    K::Float(v) => {
                        self.advance();
                        Ok(Pattern::Lit(Literal::Float(-v)))
                    }
                    other => self.error(format!(
                        "se esperaba un número después de '-', pero llegó {:?}",
                        other
                    )),
                }
            }
            other => self.error(format!("se esperaba un patrón, pero llegó {:?}", other)),
        }
    }

    // ---------- expresiones ----------

    fn expr(&mut self) -> PResult<Expr> {
        if self.check(&K::Pipe) {
            return self.lambda();
        }
        self.or_expr()
    }

    fn lambda(&mut self) -> PResult<Expr> {
        self.advance(); // |
        let mut params = Vec::new();
        if !self.check(&K::Pipe) {
            loop {
                params.push(self.expect_ident()?);
                if !self.eat(&K::Comma) {
                    break;
                }
            }
        }
        self.expect(&K::Pipe, "'|' al cerrar los parámetros de la lambda")?;
        let body = self.expr()?;
        Ok(Expr::Lambda {
            params,
            body: Box::new(body),
        })
    }

    fn or_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.and_expr()?;
        while self.eat(&K::Or) {
            let rhs = self.and_expr()?;
            lhs = binary(BinOp::Or, lhs, rhs);
        }
        Ok(lhs)
    }

    fn and_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.not_expr()?;
        while self.eat(&K::And) {
            let rhs = self.not_expr()?;
            lhs = binary(BinOp::And, lhs, rhs);
        }
        Ok(lhs)
    }

    fn not_expr(&mut self) -> PResult<Expr> {
        if self.eat(&K::Not) {
            let e = self.not_expr()?;
            return Ok(Expr::Unary {
                op: UnOp::Not,
                expr: Box::new(e),
            });
        }
        self.comparison()
    }

    fn comparison(&mut self) -> PResult<Expr> {
        let lhs = self.sum()?;
        let op = match self.peek() {
            K::EqEq => BinOp::Eq,
            K::NotEq => BinOp::Ne,
            K::Lt => BinOp::Lt,
            K::Le => BinOp::Le,
            K::Gt => BinOp::Gt,
            K::Ge => BinOp::Ge,
            _ => return Ok(lhs),
        };
        self.advance();
        let rhs = self.sum()?;
        Ok(binary(op, lhs, rhs))
    }

    fn sum(&mut self) -> PResult<Expr> {
        let mut lhs = self.mult()?;
        loop {
            let op = match self.peek() {
                K::Plus => BinOp::Add,
                K::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let rhs = self.mult()?;
            lhs = binary(op, lhs, rhs);
        }
        Ok(lhs)
    }

    fn mult(&mut self) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.peek() {
                K::Star => BinOp::Mul,
                K::Slash => BinOp::Div,
                K::Percent => BinOp::Rem,
                _ => break,
            };
            self.advance();
            let rhs = self.unary()?;
            lhs = binary(op, lhs, rhs);
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        if self.eat(&K::Minus) {
            let e = self.unary()?;
            return Ok(Expr::Unary {
                op: UnOp::Neg,
                expr: Box::new(e),
            });
        }
        self.postfix()
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.eat(&K::Dot) {
                let name = self.expect_ident()?;
                e = Expr::Field {
                    obj: Box::new(e),
                    name,
                };
            } else if self.eat(&K::LBracket) {
                let index = self.expr()?;
                self.expect(&K::RBracket, "']'")?;
                e = Expr::Index {
                    obj: Box::new(e),
                    index: Box::new(index),
                };
            } else if self.eat(&K::LParen) {
                let args = self.args()?;
                e = Expr::Call {
                    callee: Box::new(e),
                    args,
                };
            } else if self.eat(&K::Question) {
                e = Expr::Try(Box::new(e));
            } else {
                break;
            }
        }
        Ok(e)
    }

    /// Lee los argumentos de una llamada y consume el `)` final.
    fn args(&mut self) -> PResult<Vec<Arg>> {
        let mut args = Vec::new();
        while !self.check(&K::RParen) {
            let mutable = self.eat(&K::Mut);
            let value = self.expr()?;
            args.push(Arg { mutable, value });
            if !self.eat(&K::Comma) {
                break;
            }
        }
        self.expect(&K::RParen, "')'")?;
        Ok(args)
    }

    fn primary(&mut self) -> PResult<Expr> {
        match self.peek().clone() {
            K::Int(v) => {
                self.advance();
                Ok(Expr::Lit(Literal::Int(v)))
            }
            K::Float(v) => {
                self.advance();
                Ok(Expr::Lit(Literal::Float(v)))
            }
            K::Str(s) => {
                self.advance();
                Ok(Expr::Lit(Literal::Str(s)))
            }
            K::True => {
                self.advance();
                Ok(Expr::Lit(Literal::Bool(true)))
            }
            K::False => {
                self.advance();
                Ok(Expr::Lit(Literal::Bool(false)))
            }
            K::Ident(n) => {
                self.advance();
                Ok(Expr::Name(n))
            }
            K::SelfKw => {
                self.advance();
                Ok(Expr::Name("self".to_string()))
            }
            K::LParen => {
                self.advance();
                let e = self.expr()?;
                self.expect(&K::RParen, "')'")?;
                Ok(e)
            }
            K::Await => {
                self.advance();
                let e = self.postfix()?;
                Ok(Expr::Await(Box::new(e)))
            }
            K::LBracket => {
                self.advance();
                let mut items = Vec::new();
                while !self.check(&K::RBracket) {
                    items.push(self.expr()?);
                    if !self.eat(&K::Comma) {
                        break;
                    }
                }
                self.expect(&K::RBracket, "']'")?;
                Ok(Expr::List(items))
            }
            K::LBrace => {
                self.advance();
                let mut pairs = Vec::new();
                while !self.check(&K::RBrace) {
                    let key = self.expr()?;
                    self.expect(&K::Colon, "':' entre clave y valor")?;
                    let value = self.expr()?;
                    pairs.push((key, value));
                    if !self.eat(&K::Comma) {
                        break;
                    }
                }
                self.expect(&K::RBrace, "'}'")?;
                Ok(Expr::Map(pairs))
            }
            other => self.error(format!("expresión inesperada: {:?}", other)),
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
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    fn parse(src: &str) -> Program {
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        Parser::new(tokens).parse_program().expect("parser")
    }

    fn falla(src: &str) -> bool {
        match Lexer::new(src).tokenize() {
            Ok(tokens) => Parser::new(tokens).parse_program().is_err(),
            Err(_) => true,
        }
    }

    fn first_fn(src: &str) -> FnDecl {
        match parse(src).items.into_iter().next() {
            Some(Item::Fn(f)) => f,
            other => panic!("se esperaba una función, llegó {:?}", other),
        }
    }

    fn int(v: i64) -> Expr {
        Expr::Lit(Literal::Int(v))
    }

    #[test]
    fn ejemplo_api_completo() {
        let p = parse(include_str!("../ejemplos/api.lang"));
        // 2 imports + 2 contratos extern + 1 struct + 3 funciones
        assert_eq!(p.items.len(), 8);
        assert!(matches!(p.items[4], Item::Struct(_)));
    }

    #[test]
    fn modos_de_parametros() {
        let f = first_fn("fn f(a: Int, b: mut Buffer, c: own Buffer, d: str):\n    return\n");
        let modes: Vec<Mode> = f.params.iter().map(|p| p.mode).collect();
        assert_eq!(modes, vec![Mode::Read, Mode::Mut, Mode::Own, Mode::Read]);
    }

    #[test]
    fn self_con_modos() {
        let src = "impl User:\n    fn a(self):\n        return\n    fn b(mut self, n: String):\n        return\n    fn c(own self):\n        return\n";
        match parse(src).items.into_iter().next() {
            Some(Item::Impl(i)) => {
                let modes: Vec<Mode> = i.fns.iter().map(|f| f.params[0].mode).collect();
                assert_eq!(modes, vec![Mode::Read, Mode::Mut, Mode::Own]);
                assert_eq!(i.fns[0].params[0].name, "self");
                assert_eq!(i.fns[1].params.len(), 2);
            }
            other => panic!("se esperaba un impl, llegó {:?}", other),
        }
    }

    #[test]
    fn declaraciones_y_asignaciones() {
        let f = first_fn("fn f():\n    x = 1\n    var y = 2\n    y = 3\n    z: Int = 4\n");
        let b = f.body.unwrap();
        assert!(matches!(&b[0].kind, StmtKind::Assign { .. }));
        assert!(matches!(&b[1].kind, StmtKind::Let { mutable: true, .. }));
        assert!(matches!(&b[2].kind, StmtKind::Assign { .. }));
        assert!(matches!(&b[3].kind, StmtKind::Let { mutable: false, .. }));
    }

    #[test]
    fn precedencia_de_operadores() {
        let f = first_fn("fn f():\n    x = 1 + 2 * 3\n");
        let b = f.body.unwrap();
        let esperado = binary(BinOp::Add, int(1), binary(BinOp::Mul, int(2), int(3)));
        match &b[0].kind {
            StmtKind::Assign { value, .. } => assert_eq!(value, &esperado),
            otro => panic!("se esperaba una asignación, llegó {:?}", otro),
        }
    }

    #[test]
    fn if_elif_else() {
        let src = "fn f():\n    if a:\n        return 1\n    elif b:\n        return 2\n    else:\n        return 3\n";
        let b = first_fn(src).body.unwrap();
        match &b[0].kind {
            StmtKind::If {
                branches,
                else_body,
            } => {
                assert_eq!(branches.len(), 2);
                assert!(else_body.is_some());
            }
            otro => panic!("se esperaba un if, llegó {:?}", otro),
        }
    }

    #[test]
    fn match_con_brazo_de_bloque() {
        let src = "fn f():\n    match x:\n        Ok(v) -> v\n        Err(e) ->\n            log(e)\n            return\n        _ -> 0\n";
        let b = first_fn(src).body.unwrap();
        match &b[0].kind {
            StmtKind::Match { arms, .. } => {
                assert_eq!(arms.len(), 3);
                assert_eq!(arms[1].body.len(), 2);
                assert_eq!(arms[2].pattern, Pattern::Wildcard);
            }
            otro => panic!("se esperaba un match, llegó {:?}", otro),
        }
    }

    #[test]
    fn from_self_se_acepta_como_origen_contextual() {
        let source = "import rust_math\nextern \"Rust\" rust_math:\n    type TextSource\n    fn view(self: read rust_math.TextSource) -> str from self\n";
        let program = parse(source);
        let Some(Item::Extern(external)) = program.items.last() else {
            panic!("se esperaba extern Rust");
        };
        assert_eq!(external.functions[0].from.as_deref(), Some("self"));
    }

    #[test]
    fn from_contextual_y_atributo_de_variante() {
        let src = "@derive(Error)\nenum E:\n    @from Db(DbError)\n    NoEncontrado\n\nfn primera(a: str, b: str) -> str from a:\n    return a\n";
        let p = parse(src);
        match &p.items[0] {
            Item::Enum(e) => {
                assert_eq!(e.attrs[0].name, "derive");
                assert_eq!(e.variants[0].attrs[0].name, "from");
                assert_eq!(e.variants[0].fields.len(), 1);
                assert!(e.variants[1].fields.is_empty());
            }
            otro => panic!("se esperaba un enum, llegó {:?}", otro),
        }
        match &p.items[1] {
            Item::Fn(f) => assert_eq!(f.from.as_deref(), Some("a")),
            otro => panic!("se esperaba una función, llegó {:?}", otro),
        }
    }

    #[test]
    fn impl_de_trait_con_generics() {
        let src = "impl From[DbError] for ApiError:\n    fn from(e: DbError) -> ApiError:\n        return e\n";
        match parse(src).items.into_iter().next() {
            Some(Item::Impl(i)) => {
                assert_eq!(i.target.name, "From");
                assert_eq!(i.target.args.len(), 1);
                assert_eq!(i.for_type.unwrap().name, "ApiError");
                assert_eq!(i.fns[0].name, "from");
            }
            other => panic!("se esperaba un impl, llegó {:?}", other),
        }
    }

    #[test]
    fn generics_con_limites() {
        let f = first_fn("fn p[T: Describible + Clone](items: List[T]):\n    return\n");
        assert_eq!(f.generics.len(), 1);
        assert_eq!(f.generics[0].bounds.len(), 2);
    }

    #[test]
    fn trait_con_firma_y_cuerpo_por_defecto() {
        let src = "trait Describible:\n    fn describir(self) -> String\n    fn corto(self) -> String:\n        return \"x\"\n";
        match parse(src).items.into_iter().next() {
            Some(Item::Trait(t)) => {
                assert!(t.fns[0].body.is_none());
                assert!(t.fns[1].body.is_some());
            }
            other => panic!("se esperaba un trait, llegó {:?}", other),
        }
    }

    #[test]
    fn llamada_con_mut_y_try_y_await() {
        let f = first_fn("async fn f():\n    await g(mut x, 1)?\n");
        let b = f.body.unwrap();
        assert!(f.is_async);
        match &b[0].kind {
            StmtKind::Expr(Expr::Await(inner)) => match inner.as_ref() {
                Expr::Try(call) => match call.as_ref() {
                    Expr::Call { args, .. } => {
                        assert!(args[0].mutable);
                        assert!(!args[1].mutable);
                    }
                    otro => panic!("se esperaba una llamada, llegó {:?}", otro),
                },
                otro => panic!("se esperaba '?', llegó {:?}", otro),
            },
            otro => panic!("se esperaba await, llegó {:?}", otro),
        }
    }

    #[test]
    fn las_sentencias_guardan_su_linea() {
        let b = first_fn("fn f():\n    x = 1\n\n    y = 2\n").body.unwrap();
        assert_eq!(b[0].line, 2);
        assert_eq!(b[1].line, 4);
    }

    #[test]
    fn parsea_contratos_externos_con_tipos_y_receptores() {
        let src = "import db\n\nextern db:\n    type Conn\n    type Row:\n        name: String\n    fn connect(url: String) -> db.Conn\n    fn query(self: mut db.Conn, sql: String) -> db.Row\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("extern parse");
        assert!(
            matches!(program.items.last(), Some(Item::Extern(ex)) if ex.module == "db" && ex.types.len() == 2 && ex.functions.len() == 2)
        );
    }

    #[test]
    fn modo_read_explicito_en_parametros_externos() {
        let src = "import mathkit\n\nextern \"Rust\" mathkit:\n    type Counter\n    fn inspect(value: read mathkit.Counter) -> Int\n    fn value(self: read mathkit.Counter) -> Int\n";
        let program = Parser::new(Lexer::new(src).tokenize().expect("lexer"))
            .parse_program()
            .expect("extern read parse");
        let Some(Item::Extern(external)) = program.items.last() else {
            panic!("se esperaba extern Rust");
        };
        assert_eq!(external.functions[0].params[0].mode, Mode::Read);
        assert_eq!(external.functions[1].params[0].mode, Mode::Read);
    }

    #[test]
    fn parsea_abi_rust_explicito_y_mantiene_c_legacy() {
        let rust = parse(
            "import mathkit\n\nextern \"Rust\" mathkit:\n    fn add(a: Int, b: Int) -> Int\n",
        );
        assert!(matches!(
            rust.items.last(),
            Some(Item::Extern(ex)) if ex.abi == ExternAbi::Rust && ex.module == "mathkit"
        ));

        let c = parse("import mathkit\n\nextern mathkit:\n    fn add(a: Int, b: Int) -> Int\n");
        assert!(matches!(
            c.items.last(),
            Some(Item::Extern(ex)) if ex.abi == ExternAbi::C && ex.module == "mathkit"
        ));

        let explicit_c =
            parse("import mathkit\n\nextern \"C\" mathkit:\n    fn add(a: Int, b: Int) -> Int\n");
        assert!(matches!(
            explicit_c.items.last(),
            Some(Item::Extern(ex)) if ex.abi == ExternAbi::C && ex.module == "mathkit"
        ));
    }

    #[test]
    fn rechaza_abis_externos_desconocidos() {
        assert!(falla(
            "import mathkit\n\nextern \"C++\" mathkit:\n    fn add(a: Int) -> Int\n"
        ));
        assert!(falla(
            "import mathkit\n\nextern \"Rust2024\" mathkit:\n    fn add(a: Int) -> Int\n"
        ));
    }

    #[test]
    fn errores_de_sintaxis() {
        assert!(falla("fn f():\n    1 + = 2\n"));
        assert!(falla("fn f(:\n    return\n"));
        assert!(falla("x = 1\n"));
        assert!(falla("fn f():\n    f() = 3\n"));
        assert!(falla("fn f()\n    return\n"));
    }
}
