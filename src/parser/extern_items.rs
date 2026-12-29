use super::*;

impl Parser {
    /// `extern modulo:` conserva el ABI C histórico. La forma explícita
    /// `extern "Rust" modulo:` selecciona el ABI nativo Rust.
    pub(super) fn extern_decl(&mut self) -> PResult<Item> {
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
}
