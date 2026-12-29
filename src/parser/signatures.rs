use super::*;

impl Parser {
    pub(super) fn fn_decl(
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
    pub(super) fn param_mode(&mut self) -> Mode {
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
    pub(super) fn params(&mut self, allow_typed_self: bool) -> PResult<Vec<Param>> {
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
    pub(super) fn self_mode_advance(&mut self, mode: Option<Mode>) -> Option<Mode> {
        let mode = mode?;
        if mode != Mode::Read {
            self.advance(); // mut / own
        }
        self.advance(); // self
        Some(mode)
    }
}
