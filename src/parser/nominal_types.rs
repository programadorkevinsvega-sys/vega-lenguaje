use super::*;

impl Parser {
    pub(super) fn struct_decl(&mut self, attrs: Vec<Attr>) -> PResult<Item> {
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

    pub(super) fn enum_decl(&mut self, attrs: Vec<Attr>) -> PResult<Item> {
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

    pub(super) fn trait_decl(&mut self) -> PResult<Item> {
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

    pub(super) fn impl_decl(&mut self) -> PResult<Item> {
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
}
