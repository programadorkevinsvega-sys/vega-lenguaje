use super::*;

impl Gen {
    /// Une un tipo escrito (con genéricos) con un tipo concreto y anota en
    /// `subst` qué tipo corresponde a cada genérico.
    pub(super) fn match_type(
        &self,
        t: &TypeRef,
        ty: &Ty,
        generics: &[String],
        subst: &mut HashMap<String, Ty>,
    ) -> bool {
        if t.args.is_empty() && generics.contains(&t.name) {
            return match subst.get(&t.name) {
                Some(prev) => prev == ty,
                None => {
                    subst.insert(t.name.clone(), ty.clone());
                    true
                }
            };
        }
        match (t.name.as_str(), t.args.len(), ty) {
            ("Int", 0, Ty::Int)
            | ("Float", 0, Ty::Float)
            | ("Bool", 0, Ty::Bool)
            | ("String", 0, Ty::Str)
            | ("str", 0, Ty::Str)
            | ("Unit", 0, Ty::Unit)
            | ("Error", 0, Ty::Error) => true,
            ("Option", 1, Ty::Option(i)) => self.match_type(&t.args[0], i, generics, subst),
            ("List", 1, Ty::List(i)) => self.match_type(&t.args[0], i, generics, subst),
            ("Map", 2, Ty::Map(a, b)) => {
                self.match_type(&t.args[0], a, generics, subst)
                    && self.match_type(&t.args[1], b, generics, subst)
            }
            ("Result", 2, Ty::Result(a, b)) => {
                self.match_type(&t.args[0], a, generics, subst)
                    && self.match_type(&t.args[1], b, generics, subst)
            }
            (n, 0, Ty::Handle(h)) => n == h,
            (n, 0, Ty::ExternHandle(h)) => n == h,
            (n, 0, Ty::Struct(s)) | (n, 0, Ty::Enum(s)) => n == s,
            (n, k, Ty::Struct(s)) | (n, k, Ty::Enum(s)) if k > 0 => match self.instances.get(s) {
                Some((tpl, targs)) if tpl == n && targs.len() == k => {
                    (0..k).all(|i| self.match_type(&t.args[i], &targs[i], generics, subst))
                }
                _ => false,
            },
            _ => false,
        }
    }

    pub(super) fn instantiate_struct(&mut self, tpl: &str, args: Vec<Ty>) -> R<Ty> {
        let decl = match self.struct_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un struct genérico", tpl)),
        };
        if decl.generics.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} tipo(s) genérico(s), pero recibió {}",
                tpl,
                decl.generics.len(),
                args.len()
            ));
        }
        let parts: Vec<String> = args.iter().map(mangle).collect();
        let inst = format!("{}_{}", tpl, parts.join("_"));
        if !self.struct_names.contains(&inst) {
            self.struct_names.insert(inst.clone());
            self.instances
                .insert(inst.clone(), (tpl.to_string(), args.clone()));
            let subst: HashMap<String, Ty> = decl
                .generics
                .iter()
                .map(|g| g.name.clone())
                .zip(args.iter().cloned())
                .collect();
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let mut fields = Vec::new();
            let mut failure = None;
            for f in &decl.fields {
                match self.lower(&f.ty) {
                    Ok(t) => fields.push((f.name.clone(), t)),
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                }
            }
            self.cur_subst = saved;
            if let Some(e) = failure {
                return Err(e);
            }
            self.structs.insert(inst.clone(), fields);
        }
        Ok(Ty::Struct(inst))
    }

    pub(super) fn instantiate_enum(&mut self, tpl: &str, args: Vec<Ty>) -> R<Ty> {
        let decl = match self.enum_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un enum genérico", tpl)),
        };
        if decl.generics.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} tipo(s) genérico(s), pero recibió {}",
                tpl,
                decl.generics.len(),
                args.len()
            ));
        }
        let parts: Vec<String> = args.iter().map(mangle).collect();
        let inst = format!("{}_{}", tpl, parts.join("_"));
        if !self.enum_names.contains(&inst) {
            self.enum_names.insert(inst.clone());
            self.instances
                .insert(inst.clone(), (tpl.to_string(), args.clone()));
            let subst: HashMap<String, Ty> = decl
                .generics
                .iter()
                .map(|g| g.name.clone())
                .zip(args.iter().cloned())
                .collect();
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let mut variants = Vec::new();
            let mut failure = None;
            'vars: for v in &decl.variants {
                let mut tys = Vec::new();
                for vf in &v.fields {
                    match self.lower(&vf.ty) {
                        Ok(t) => tys.push(t),
                        Err(e) => {
                            failure = Some(e);
                            break 'vars;
                        }
                    }
                }
                variants.push((v.name.clone(), tys));
            }
            self.cur_subst = saved;
            if let Some(e) = failure {
                return Err(e);
            }
            self.enums.insert(inst.clone(), variants);
        }
        Ok(Ty::Enum(inst))
    }

    /// Instancia de una función genérica para unos tipos concretos.
    pub(super) fn instantiate_fn(
        &mut self,
        decl: &FnDecl,
        subst: &HashMap<String, Ty>,
    ) -> R<FnDef> {
        let order: Vec<Ty> = decl
            .generics
            .iter()
            .map(|g| subst.get(&g.name).cloned().unwrap_or(Ty::Unit))
            .collect();
        let parts: Vec<String> = order.iter().map(mangle).collect();
        let key = format!("{}<{}>", decl.name, parts.join(","));
        if let Some(d) = self.inst_fns.get(&key) {
            return Ok(d.clone());
        }
        let c_name = format!("lg_{}__{}", decl.name, parts.join("_"));
        let saved = std::mem::replace(&mut self.cur_subst, subst.clone());
        let def = self.build_def(decl, None, c_name);
        self.cur_subst = saved;
        let def = def?;
        self.inst_fns.insert(key, def.clone());
        self.pending
            .push((decl.clone(), def.clone(), subst.clone()));
        Ok(def)
    }
}
