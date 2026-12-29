use super::*;

impl Tc {
    pub(super) fn ffi_has_owned_resources(
        &self,
        ty: &Type,
        generics: &[String],
        seen: &mut HashSet<String>,
    ) -> bool {
        match ty {
            Type::Con(name, args) => {
                if args.is_empty() && generics.iter().any(|g| g == name) {
                    return false;
                }
                match name.as_str() {
                    "Int" | "Int8" | "Int16" | "Int32" | "Int64" | "UInt" | "UInt8" | "UInt16"
                    | "UInt32" | "UInt64" | "Float" | "Float32" | "Float64" | "Bool" | "Char"
                    | "Unit" => false,
                    "String" | "str" | "Error" | "List" | "Map" => true,
                    "Option" | "Result" => args
                        .iter()
                        .any(|arg| self.ffi_has_owned_resources(arg, generics, seen)),
                    _ => {
                        if self.external_opaque_types.contains(name) {
                            return true;
                        }
                        if let Some(info) = self.structs.get(name) {
                            if !seen.insert(name.clone()) {
                                return true;
                            }
                            let found = info.fields.iter().any(|(_, field)| {
                                self.ffi_has_owned_resources(field, generics, seen)
                            });
                            seen.remove(name);
                            return found;
                        }
                        if let Some(info) = self.enums.get(name) {
                            if !seen.insert(name.clone()) {
                                return true;
                            }
                            let found = info.variants.iter().any(|(_, fs)| {
                                fs.iter().any(|field| {
                                    self.ffi_has_owned_resources(field, generics, seen)
                                })
                            });
                            seen.remove(name);
                            return found;
                        }
                        true
                    }
                }
            }
            Type::Fn(_, _) | Type::Var(_) | Type::Dyn => true,
            Type::Never => false,
        }
    }

    pub(super) fn validate_external_ffi_params(&mut self, external: &ExternDecl) {
        for function in &external.functions {
            self.cur_fn = format!("{}::{}", external.module, function.name);
            let generics = names_of(&function.generics);
            for param in &function.params {
                let Some(type_ref) = &param.ty else {
                    continue;
                };
                let ty = self.lower(type_ref, &generics);
                let direct_string = matches!(&ty, Type::Con(name, args) if args.is_empty() && (name == "String" || name == "str"));
                let opaque = matches!(&ty, Type::Con(name, args) if args.is_empty() && self.external_opaque_types.contains(name));
                let rust_mut_string = external.abi == ExternAbi::Rust
                    && param.mode == Mode::Mut
                    && matches!(&ty, Type::Con(name, args) if name == "String" && args.is_empty());
                if (param.mode == Mode::Read && (direct_string || opaque))
                    || (param.mode == Mode::Mut && opaque)
                    || rust_mut_string
                {
                    continue;
                }
                let mut seen = HashSet::new();
                if matches!(param.mode, Mode::Read | Mode::Mut)
                    && self.ffi_has_owned_resources(&ty, &generics, &mut seen)
                {
                    self.err(format!("el parámetro externo `{}` usa {:?} sobre un tipo con recursos; no existe una vista ABI no propietaria recursiva para esa firma", param.name, param.mode));
                }
            }
        }
    }

    // ---------- declaraciones ----------

    pub(super) fn lower(&mut self, t: &TypeRef, generics: &[String]) -> Type {
        if t.args.iter().any(type_ref_contains_view) {
            self.err(format!(
                "una vista no puede almacenarse dentro del tipo propietario {}",
                t.name
            ));
            return Type::Dyn;
        }
        let args: Vec<Type> = t.args.iter().map(|a| self.lower(a, generics)).collect();
        if args.is_empty() && generics.contains(&t.name) {
            return con0(&t.name);
        }
        if t.name.contains('.') {
            let head = t.name.split('.').next().unwrap_or("").to_string();
            if !self.modules.contains(&head)
                || (!self.external_types.contains(&t.name)
                    && !self.contracts.has_receiver_type(&t.name))
            {
                self.err(format!(
                    "tipo externo `{}` sin declaración verificable en un bloque `extern`",
                    t.name
                ));
                return Type::Dyn;
            }
            return Type::Con(t.name.clone(), args);
        }
        if !self.type_names.contains(&t.name) {
            self.err(format!("tipo desconocido `{}`", t.name));
            return Type::Dyn;
        }
        Type::Con(t.name.clone(), args)
    }

    pub(super) fn lower_here(&mut self, t: &TypeRef) -> Type {
        let g = self.cur_generics.clone();
        self.lower(t, &g)
    }

    pub(super) fn fn_info(&mut self, f: &FnDecl) -> FnInfo {
        self.cur_fn = f.name.clone();
        if f.is_async
            && (f.ret.as_ref().is_some_and(type_ref_contains_view)
                || f.params
                    .iter()
                    .any(|param| param.ty.as_ref().is_some_and(type_ref_contains_view)))
        {
            self.err("una función async no puede recibir ni retornar vistas".to_string());
        }
        let returns_view = f
            .ret
            .as_ref()
            .is_some_and(|ret| ret.name == "str" || ret.name == "Slice");
        match (returns_view, f.from.as_deref()) {
            (true, None) => self.err(
                "una función que retorna una vista debe declarar su origen con `from`".to_string(),
            ),
            (true, Some("self")) => {
                let receiver = f.params.first().filter(|param| param.name == "self");
                if !receiver.is_some_and(|param| param.mode == Mode::Read) {
                    self.err("una vista `from self` requiere un receptor `read`".to_string());
                }
            }
            (true, Some(origin)) => {
                let source = f.params.iter().find(|param| param.name == origin);
                let requires_text_source = f.ret.as_ref().is_some_and(|ret| ret.name == "str");
                if !source.is_some_and(|param| {
                    param.mode == Mode::Read
                        && param.ty.as_ref().is_some_and(|ty| {
                            !requires_text_source || ty.name == "String" || ty.name == "str"
                        })
                }) {
                    let expected = if requires_text_source {
                        "read String o read str"
                    } else {
                        "un parámetro read"
                    };
                    self.err(format!("el origen `from {}` debe ser {}", origin, expected));
                }
            }
            (false, Some(_)) => self.err(
                "`from` solo puede declararse cuando la función retorna una vista".to_string(),
            ),
            (false, None) => {}
        }
        let generics = names_of(&f.generics);
        let mut bounds = Vec::new();
        for g in &f.generics {
            let bs: Vec<String> = g.bounds.iter().map(|b| b.name.clone()).collect();
            for b in &bs {
                if !self.traits.contains_key(b) && !is_std_trait(b) {
                    self.err(format!("trait desconocido `{}`", b));
                }
            }
            bounds.push((g.name.clone(), bs));
        }
        let mut params = Vec::new();
        for p in f.params.iter().filter(|p| p.name != "self") {
            let t = match &p.ty {
                Some(t) => self.lower(t, &generics),
                None => Type::Dyn,
            };
            params.push(t);
        }
        let ret = match &f.ret {
            Some(t) => self.lower(t, &generics),
            None => unit(),
        };
        FnInfo {
            generics,
            bounds,
            params,
            ret,
            is_async: f.is_async,
        }
    }
}
