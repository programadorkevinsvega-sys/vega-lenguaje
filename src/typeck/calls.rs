use super::*;

impl Tc {
    pub(super) fn apply(&mut self, what: &str, params: &[Type], ret: Type, args: &[Arg]) -> Type {
        if params.len() != args.len() {
            self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                what,
                params.len(),
                args.len()
            ));
            self.infer_args(args);
            return ret;
        }
        for (i, (p, a)) in params.iter().zip(args.iter()).enumerate() {
            let key = &a.value as *const Expr as usize;
            self.facts.expected_argument_types.insert(key, p.clone());
            let at = self.infer(&a.value);
            self.expect(&at, p, &format!("argumento {} de `{}`", i + 1, what));
            self.facts
                .expected_argument_kinds
                .insert(key, self.classify(p));
        }
        ret
    }

    pub(super) fn apply_value(&mut self, what: &str, t: Type, args: &[Arg]) -> Type {
        match self.resolve(&t) {
            Type::Fn(ps, r) => self.apply(what, &ps, *r, args),
            Type::Dyn | Type::Var(_) | Type::Never => {
                self.infer_args(args);
                Type::Dyn
            }
            other => {
                let s = self.show(&other);
                self.err(format!("`{}` no es una función (es `{}`)", what, s));
                self.infer_args(args);
                Type::Dyn
            }
        }
    }

    pub(super) fn call_fn(&mut self, name: &str, info: &FnInfo, args: &[Arg]) -> Type {
        let (ps, ret, map) = self.instantiate(info);
        let ret = if info.is_async {
            con("Future", vec![ret])
        } else {
            ret
        };
        let result = self.apply(name, &ps, ret, args);
        self.check_bounds(name, info, &map);
        result
    }

    pub(super) fn struct_ctor(&mut self, name: &str) -> Option<(Vec<Type>, Type)> {
        let info = self.structs.get(name)?.clone();
        let mut map = HashMap::new();
        let mut vars = Vec::new();
        for g in &info.generics {
            let v = self.fresh();
            map.insert(g.clone(), v.clone());
            vars.push(v);
        }
        let ps = info
            .fields
            .iter()
            .map(|(_, t)| subst_names(t, &map))
            .collect();
        Some((ps, Type::Con(name.to_string(), vars)))
    }

    pub(super) fn variant_value(&mut self, name: &str, hint: Option<&str>) -> Option<Type> {
        let (en, idx) = self.find_variant(name, hint)?;
        let info = self.enums.get(&en)?.clone();
        let mut map = HashMap::new();
        let mut vars = Vec::new();
        for g in &info.generics {
            let v = self.fresh();
            map.insert(g.clone(), v.clone());
            vars.push(v);
        }
        let payload: Vec<Type> = info.variants[idx]
            .1
            .iter()
            .map(|t| subst_names(t, &map))
            .collect();
        let et = Type::Con(en, vars);
        Some(if payload.is_empty() {
            et
        } else {
            Type::Fn(payload, Box::new(et))
        })
    }

    pub(super) fn call(&mut self, callee: &Expr, args: &[Arg]) -> Type {
        match callee {
            Expr::Name(f) => {
                if let Some(t) = self.lookup(f) {
                    return self.apply_value(f, t, args);
                }
                if let Some(info) = self.fns.get(f).cloned() {
                    return self.call_fn(f, &info, args);
                }
                if let Some((ps, st)) = self.struct_ctor(f) {
                    return self.apply(f, &ps, st, args);
                }
                if let Some(t) = self.variant_value(f, None) {
                    return match t {
                        Type::Fn(ps, r) => self.apply(f, &ps, *r, args),
                        other => {
                            self.err(format!(
                                "la variante `{}` no tiene datos y no se puede llamar",
                                f
                            ));
                            self.infer_args(args);
                            other
                        }
                    };
                }
                if let Some(Type::Fn(ps, r)) = builtin_fn_type(f) {
                    return self.apply(f, &ps, *r, args);
                }
                self.err(format!("función no definida: `{}`", f));
                self.infer_args(args);
                Type::Dyn
            }
            Expr::Field { obj, name } => self.method_call(obj, name, args),
            other => {
                let t = self.infer(other);
                self.apply_value("<expresión>", t, args)
            }
        }
    }
}
