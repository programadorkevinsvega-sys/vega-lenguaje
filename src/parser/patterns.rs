use super::*;

impl Parser {
    pub(super) fn pattern(&mut self) -> PResult<Pattern> {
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
}
