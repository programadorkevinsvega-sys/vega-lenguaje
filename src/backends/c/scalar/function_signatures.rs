use super::*;

impl Gen {
    /// Funciones de un impl, más los métodos por defecto de su trait que el
    /// impl no sobrescribe.
    pub(super) fn impl_fns(&self, i: &ImplDecl) -> Vec<FnDecl> {
        let mut fns: Vec<FnDecl> = i.fns.clone();
        if i.for_type.is_some() {
            if let Some(defaults) = self.trait_decls.get(&i.target.name) {
                for d in defaults {
                    if d.body.is_some() && !fns.iter().any(|f| f.name == d.name) {
                        fns.push(d.clone());
                    }
                }
            }
        }
        fns
    }

    pub(super) fn external_fn_def(&mut self, f: &FnDecl, c_name: String) -> R<FnDef> {
        let mut params = Vec::new();
        let mut has_self = false;
        for p in &f.params {
            let tr = match &p.ty {
                Some(t) => t,
                None => return self.err(format!("el parámetro externo {} no tiene tipo", p.name)),
            };
            let ty = self.lower(tr)?;
            has_self |= p.name == "self";
            params.push((p.name.clone(), p.mode, ty));
        }
        let ret = match &f.ret {
            Some(t) => self.lower(t)?,
            None => return self.err(format!("la función externa {} no declara retorno", f.name)),
        };
        Ok(FnDef {
            c_name,
            params,
            ret,
            has_self,
            is_external: true,
        })
    }

    /// Rechaza parámetros prestados cuya representación C expondría ownership
    /// interno. Los strings read se convierten a lg_str_view; las estructuras
    /// con recursos esperan una vista ABI recursiva que todavía no existe.
    pub(super) fn validate_external_param(&self, name: &str, mode: Mode, ty: &Ty) -> R<()> {
        match mode {
            Mode::Read if matches!(ty, Ty::Str | Ty::ExternHandle(_)) => Ok(()),
            Mode::Mut if matches!(ty, Ty::ExternHandle(_)) => Ok(()),
            Mode::Read | Mode::Mut if self.droppable(ty) => self.err(format!(
                "el parámetro externo `{}` usa {:?} sobre un tipo con recursos ({}); su vista ABI no propietaria todavía no está implementada",
                name,
                mode,
                mangle(ty)
            )),
            _ => Ok(()),
        }
    }

    pub(super) fn external_param_cty(&mut self, name: &str, mode: Mode, ty: &Ty) -> R<String> {
        self.validate_external_param(name, mode, ty)?;
        if mode == Mode::Read && *ty == Ty::Str {
            Ok("lg_str_view".to_string())
        } else {
            Ok(self.cty(ty))
        }
    }

    pub(super) fn external_proto(&mut self, def: &FnDef) -> R<String> {
        let ret = self.cty(&def.ret);
        let mut params = Vec::new();
        for (i, (name, mode, ty)) in def.params.iter().enumerate() {
            let ct = self.external_param_cty(name, *mode, ty)?;
            let ident = format!("a{}_{}", i, c_ident(name));
            params.push(match mode {
                Mode::Mut => format!("{} *{}", ct, ident),
                Mode::Read => format!("const {} {}", ct, ident),
                Mode::Own => format!("{} {}", ct, ident),
            });
        }
        Ok(format!(
            "extern {} {}({});\n",
            ret,
            def.c_name,
            if params.is_empty() {
                "void".to_string()
            } else {
                params.join(", ")
            }
        ))
    }

    pub(super) fn fn_def(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        suffix: Option<&str>,
    ) -> R<FnDef> {
        if !f.generics.is_empty() {
            return self.err(format!(
                "la función `{}` es genérica: solo se soportan funciones libres genéricas",
                f.name
            ));
        }
        if f.is_async {
            return self.err(format!(
                "la función `{}` es async: no soportado todavía",
                f.name
            ));
        }
        self.build_def(f, owner, c_name_of(f, owner, suffix))
    }

    /// Firma lowered de una función (con `cur_subst` si es una instancia).
    pub(super) fn build_def(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        c_name: String,
    ) -> R<FnDef> {
        let mut params = Vec::new();
        let mut has_self = false;
        for p in &f.params {
            if p.name == "self" {
                let o = match owner {
                    Some(o) => o,
                    None => return self.err("`self` fuera de un impl"),
                };
                let ty = if self.struct_names.contains(o) {
                    Ty::Struct(o.to_string())
                } else {
                    Ty::Enum(o.to_string())
                };
                params.push(("self".to_string(), p.mode, ty));
                has_self = true;
            } else {
                let tr = match &p.ty {
                    Some(t) => t,
                    None => return self.err(format!("el parámetro `{}` no tiene tipo", p.name)),
                };
                let ty = self.lower(tr)?;
                params.push((p.name.clone(), p.mode, ty));
            }
        }
        let ret = match &f.ret {
            Some(t) => self.lower(t)?,
            None => Ty::Unit,
        };
        Ok(FnDef {
            c_name,
            params,
            ret,
            has_self,
            is_external: false,
        })
    }
}
