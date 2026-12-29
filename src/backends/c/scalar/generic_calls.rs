use super::*;

impl Gen {
    pub(super) fn call_external_generic(
        &mut self,
        module: &str,
        decl: &FnDecl,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> R<Val> {
        if decl.params.iter().any(|p| p.name == "self") {
            return self.err("los métodos externos genéricos aún no tienen ABI especializado");
        }
        if decl.params.len() != args.len() {
            return self.err(format!(
                "{}.{} espera {} argumento(s), pero recibió {}",
                module,
                decl.name,
                decl.params.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for arg in args {
            vals.push(self.expr(&arg.value, None)?);
        }
        let mut subst = HashMap::new();
        for (param, value) in decl.params.iter().zip(vals.iter()) {
            let pattern = match &param.ty {
                Some(t) => t,
                None => return self.err(format!("parámetro externo {} sin tipo", param.name)),
            };
            if !self.match_type(pattern, &value.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de {}.{} desde {}",
                    module, decl.name, param.name
                ));
            }
        }
        if let (Some(ret_pattern), Some(expected_ty)) = (&decl.ret, expected) {
            if !self.match_type(ret_pattern, expected_ty, &generics, &mut subst) {
                return self.err(format!(
                    "tipo esperado incompatible con el retorno de {}.{}",
                    module, decl.name
                ));
            }
        }
        if generics.iter().any(|g| !subst.contains_key(g)) {
            return self.err(format!(
                "no se pueden inferir todos los parámetros genéricos de {}.{}",
                module, decl.name
            ));
        }

        let ordered: Vec<Ty> = generics.iter().map(|g| subst[g].clone()).collect();
        let suffix = ordered.iter().map(mangle).collect::<Vec<_>>().join("_");
        let key = format!("{}::{}<{}>", module, decl.name, suffix);
        let def = if let Some(def) = self.external_instances.get(&key) {
            def.clone()
        } else {
            let symbol = format!("{}__{}", ffi_symbol(module, None, &decl.name), suffix);
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let lowered = self.external_fn_def(decl, symbol);
            self.cur_subst = saved;
            let def = lowered?;
            let proto = self.external_proto(&def)?;
            self.protos.push_str(&proto);
            self.ffi_protos.push_str(&proto);
            self.external_instances.insert(key, def.clone());
            def
        };
        self.call_def_vals(&def, None, vals)
    }

    pub(super) fn call_generic(
        &mut self,
        decl: &FnDecl,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> R<Val> {
        if decl.params.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                decl.name,
                decl.params.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.expr(&a.value, None)?);
        }
        let mut subst: HashMap<String, Ty> = HashMap::new();
        for (p, v) in decl.params.iter().zip(vals.iter()) {
            let tr = match &p.ty {
                Some(t) => t,
                None => return self.err(format!("el parámetro `{}` no tiene tipo", p.name)),
            };
            if !self.match_type(tr, &v.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de `{}`: el argumento `{}` no coincide",
                    decl.name, p.name
                ));
            }
        }
        if let (Some(rt), Some(exp)) = (&decl.ret, expected) {
            let _ = self.match_type(rt, exp, &generics, &mut subst);
        }
        for g in &generics {
            if !subst.contains_key(g) {
                return self.err(format!(
                    "no se puede inferir el tipo `{}` de `{}`; pásalo en un argumento o anota el tipo del resultado",
                    g, decl.name
                ));
            }
        }
        let def = self.instantiate_fn(decl, &subst)?;
        self.call_def_vals(&def, None, vals)
    }

    pub(super) fn generic_struct_ctor(
        &mut self,
        tpl: &str,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> R<Val> {
        if let Some(Ty::Struct(inst)) = expected {
            let same = self.instances.get(inst).is_some_and(|(t, _)| t == tpl);
            if same {
                let inst = inst.clone();
                return self.struct_ctor(&inst, args);
            }
        }
        let decl = match self.struct_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un struct genérico", tpl)),
        };
        if decl.fields.len() != args.len() {
            return self.err(format!(
                "`{}` tiene {} campo(s), pero se pasaron {}",
                tpl,
                decl.fields.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.expr(&a.value, None)?);
        }
        let mut subst: HashMap<String, Ty> = HashMap::new();
        for (f, v) in decl.fields.iter().zip(vals.iter()) {
            if !self.match_type(&f.ty, &v.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de `{}`: el campo `{}` no coincide",
                    tpl, f.name
                ));
            }
        }
        let mut targs = Vec::new();
        for g in &generics {
            match subst.get(g) {
                Some(t) => targs.push(t.clone()),
                None => {
                    return self.err(format!(
                        "no se puede inferir el tipo `{}` de `{}`; anota el tipo de la variable",
                        g, tpl
                    ))
                }
            }
        }
        let ty = self.instantiate_struct(tpl, targs)?;
        let inst = match &ty {
            Ty::Struct(n) => n.clone(),
            _ => return self.err("tipo interno inválido"),
        };
        self.struct_ctor_vals(&inst, vals)
    }

    pub(super) fn generic_enum_ctor(
        &mut self,
        tpl: &str,
        v: &str,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> R<Val> {
        if let Some(Ty::Enum(inst)) = expected {
            let same = self.instances.get(inst).is_some_and(|(t, _)| t == tpl);
            if same {
                let inst = inst.clone();
                return self.enum_ctor(&inst, v, args);
            }
        }
        let decl = match self.enum_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un enum genérico", tpl)),
        };
        let variant = match decl.variants.iter().find(|x| x.name == v) {
            Some(x) => x.clone(),
            None => return self.err(format!("el enum `{}` no tiene la variante `{}`", tpl, v)),
        };
        if variant.fields.len() != args.len() {
            return self.err(format!(
                "la variante `{}` tiene {} campo(s), pero se pasaron {}",
                v,
                variant.fields.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.expr(&a.value, None)?);
        }
        let mut subst: HashMap<String, Ty> = HashMap::new();
        for (vf, val) in variant.fields.iter().zip(vals.iter()) {
            if !self.match_type(&vf.ty, &val.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de `{}`: un argumento no coincide",
                    v
                ));
            }
        }
        let mut targs = Vec::new();
        for g in &generics {
            match subst.get(g) {
                Some(t) => targs.push(t.clone()),
                None => {
                    return self.err(format!(
                        "no se puede inferir el tipo `{}` de `{}`; anota el tipo de la variable",
                        g, v
                    ))
                }
            }
        }
        let ty = self.instantiate_enum(tpl, targs)?;
        let inst = match &ty {
            Ty::Enum(n) => n.clone(),
            _ => return self.err("tipo interno inválido"),
        };
        self.enum_ctor_vals(&inst, v, vals)
    }
}
