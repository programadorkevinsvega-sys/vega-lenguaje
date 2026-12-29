use super::*;

impl Parser {
    // ---------- declaraciones ----------

    pub(super) fn item(&mut self) -> PResult<Item> {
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
    pub(super) fn attrs(&mut self, newline: bool) -> PResult<Vec<Attr>> {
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

    pub(super) fn generics_opt(&mut self) -> PResult<Vec<GenericParam>> {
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

    pub(super) fn type_ref(&mut self) -> PResult<TypeRef> {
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
}
