use super::*;

impl Gen {
    /// `x.clone()`: copia profunda (o la misma copia si el tipo no tiene memoria propia).
    pub(super) fn clone_value(&mut self, v: Val) -> R<Val> {
        let ty = v.ty.clone();
        if self.droppable(&ty) && !self.cloneable(&ty) {
            return self.err(format!(
                "el tipo {} contiene recursos no clonables",
                mangle(&ty)
            ));
        }
        match self.glue_clone(&ty) {
            Some(cf) => {
                let c = self.borrow_all(vec![v], &ty, |n| format!("{}({})", cf, n[0]));
                Ok(self.fresh_val(c, ty))
            }
            None => Ok(self.stat(v.c, ty)),
        }
    }

    pub(super) fn struct_ctor(&mut self, sn: &str, args: &[Arg]) -> R<Val> {
        let fields = self.structs.get(sn).cloned().unwrap_or_default();
        if fields.len() != args.len() {
            return self.err(format!(
                "`{}` tiene {} campo(s), pero se pasaron {}",
                sn,
                fields.len(),
                args.len()
            ));
        }
        let mut vals = Vec::new();
        for ((_, fty), a) in fields.iter().zip(args.iter()) {
            vals.push(self.expr(&a.value, Some(fty))?);
        }
        self.struct_ctor_vals(sn, vals)
    }

    pub(super) fn struct_ctor_vals(&mut self, sn: &str, vals: Vec<Val>) -> R<Val> {
        let fields = self.structs.get(sn).cloned().unwrap_or_default();
        let ty = Ty::Struct(sn.to_string());
        let ct = self.cty(&ty);
        let mut inits = Vec::new();
        for ((fname, _), v) in fields.iter().zip(vals) {
            let c = self.consume(v);
            inits.push(format!(".f_{} = {}", fname, c));
        }
        let body = if inits.is_empty() {
            "0".to_string()
        } else {
            inits.join(", ")
        };
        Ok(self.fresh_val(format!("(({}){{ {} }})", ct, body), ty))
    }

    pub(super) fn enum_ctor(&mut self, en: &str, v: &str, args: &[Arg]) -> R<Val> {
        let variants = self.enums.get(en).cloned().unwrap_or_default();
        let tys = match variants.iter().find(|(n, _)| n == v) {
            Some((_, t)) => t.clone(),
            None => return self.err(format!("el enum `{}` no tiene la variante `{}`", en, v)),
        };
        if tys.len() != args.len() {
            return self.err(format!(
                "la variante `{}` tiene {} campo(s), pero se pasaron {}",
                v,
                tys.len(),
                args.len()
            ));
        }
        let mut vals = Vec::new();
        for (t, a) in tys.iter().zip(args.iter()) {
            vals.push(self.expr(&a.value, Some(t))?);
        }
        self.enum_ctor_vals(en, v, vals)
    }

    pub(super) fn enum_ctor_vals(&mut self, en: &str, v: &str, vals: Vec<Val>) -> R<Val> {
        let ty = Ty::Enum(en.to_string());
        self.cty(&ty);
        let mut cargs = Vec::new();
        for val in vals {
            let c = self.consume(val);
            cargs.push(c);
        }
        let call = if cargs.is_empty() {
            format!("lg_{}_mk_{}()", en, v)
        } else {
            format!("lg_{}_mk_{}({})", en, v, cargs.join(", "))
        };
        Ok(self.fresh_val(call, ty))
    }

    pub(super) fn builtin_variant(
        &mut self,
        f: &str,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> R<Val> {
        if args.len() != 1 {
            return self.err(format!("`{}` recibe un argumento", f));
        }
        match f {
            "Some" => {
                let inner_expected = match expected {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let v = self.expr(&args[0].value, inner_expected.as_ref())?;
                let vt = v.ty.clone();
                let c = self.consume(v);
                let ty = match expected {
                    Some(Ty::Option(_)) => expected
                        .cloned()
                        .unwrap_or_else(|| Ty::Option(Box::new(vt.clone()))),
                    _ => Ty::Option(Box::new(vt)),
                };
                let name = self.cty(&ty);
                Ok(self.fresh_val(
                    format!("(({}){{ .is_some = true, .value = {} }})", name, c),
                    ty,
                ))
            }
            "Ok" | "Err" => {
                let (t, e) = match expected {
                    Some(Ty::Result(t, e)) => ((**t).clone(), (**e).clone()),
                    _ => {
                        return self.err(format!(
                            "no se puede inferir el tipo completo de `{}(...)`; anota el tipo de la variable o devuélvelo directamente",
                            f
                        ))
                    }
                };
                let ty = Ty::Result(Box::new(t.clone()), Box::new(e.clone()));
                let name = self.cty(&ty);
                if f == "Ok" {
                    let v = self.expr(&args[0].value, Some(&t))?;
                    let c = self.consume(v);
                    Ok(self.fresh_val(
                        format!("(({}){{ .ok = true, .as = {{ .ok_v = {} }} }})", name, c),
                        ty,
                    ))
                } else {
                    let v = self.expr(&args[0].value, Some(&e))?;
                    let c = self.consume(v);
                    Ok(self.fresh_val(
                        format!("(({}){{ .ok = false, .as = {{ .err_v = {} }} }})", name, c),
                        ty,
                    ))
                }
            }
            _ => self.err("variante interna desconocida"),
        }
    }
}
