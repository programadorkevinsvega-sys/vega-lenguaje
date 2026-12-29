use super::*;

impl Parser {
    // ---------- sentencias ----------

    pub(super) fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.expect(&K::Newline, "salto de línea antes del bloque")?;
        self.expect(&K::Indent, "bloque indentado")?;
        let mut stmts = Vec::new();
        while !self.check(&K::Dedent) && !self.check(&K::Eof) {
            stmts.push(self.statement()?);
        }
        self.expect(&K::Dedent, "fin del bloque")?;
        Ok(stmts)
    }

    pub(super) fn statement(&mut self) -> PResult<Stmt> {
        let line = self.tokens[self.pos].line;
        let kind = self.statement_kind()?;
        Ok(Stmt { kind, line })
    }

    pub(super) fn statement_kind(&mut self) -> PResult<StmtKind> {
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

    pub(super) fn if_stmt(&mut self) -> PResult<StmtKind> {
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

    pub(super) fn for_stmt(&mut self) -> PResult<StmtKind> {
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

    pub(super) fn match_stmt(&mut self) -> PResult<StmtKind> {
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
}
