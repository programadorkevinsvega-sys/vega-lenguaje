use super::*;

impl Parser {
    // ---------- expresiones ----------

    pub(super) fn expr(&mut self) -> PResult<Expr> {
        if self.check(&K::Pipe) {
            return self.lambda();
        }
        self.or_expr()
    }

    pub(super) fn lambda(&mut self) -> PResult<Expr> {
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

    pub(super) fn or_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.and_expr()?;
        while self.eat(&K::Or) {
            let rhs = self.and_expr()?;
            lhs = binary(BinOp::Or, lhs, rhs);
        }
        Ok(lhs)
    }

    pub(super) fn and_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.not_expr()?;
        while self.eat(&K::And) {
            let rhs = self.not_expr()?;
            lhs = binary(BinOp::And, lhs, rhs);
        }
        Ok(lhs)
    }

    pub(super) fn not_expr(&mut self) -> PResult<Expr> {
        if self.eat(&K::Not) {
            let e = self.not_expr()?;
            return Ok(Expr::Unary {
                op: UnOp::Not,
                expr: Box::new(e),
            });
        }
        self.comparison()
    }

    pub(super) fn comparison(&mut self) -> PResult<Expr> {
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

    pub(super) fn sum(&mut self) -> PResult<Expr> {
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

    pub(super) fn mult(&mut self) -> PResult<Expr> {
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

    pub(super) fn unary(&mut self) -> PResult<Expr> {
        if self.eat(&K::Minus) {
            let e = self.unary()?;
            return Ok(Expr::Unary {
                op: UnOp::Neg,
                expr: Box::new(e),
            });
        }
        self.postfix()
    }

    pub(super) fn postfix(&mut self) -> PResult<Expr> {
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
    pub(super) fn args(&mut self) -> PResult<Vec<Arg>> {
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

    pub(super) fn primary(&mut self) -> PResult<Expr> {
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
