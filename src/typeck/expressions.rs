use super::*;

impl Tc {
    pub(super) fn name_type(&mut self, n: &str) -> Type {
        if let Some(t) = self.lookup(n) {
            return t;
        }
        if let Some(info) = self.fns.get(n).cloned() {
            let (ps, r, _) = self.instantiate(&info);
            let r = if info.is_async {
                con("Future", vec![r])
            } else {
                r
            };
            return Type::Fn(ps, Box::new(r));
        }
        if let Some(t) = self.variant_value(n, None) {
            return t;
        }
        if self.modules.contains(n) {
            return Type::Dyn;
        }
        if let Some(t) = builtin_fn_type(n) {
            return t;
        }
        if n == "unit" {
            return unit();
        }
        if let Some((ps, st)) = self.struct_ctor(n) {
            return Type::Fn(ps, Box::new(st));
        }
        self.err(format!("nombre no definido: `{}`", n));
        Type::Dyn
    }

    pub(super) fn field(&mut self, obj: &Expr, name: &str) -> Type {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() {
                if self.enums.contains_key(o) {
                    return match self.variant_value(name, Some(o.as_str())) {
                        Some(t) => t,
                        None => {
                            self.err(format!("el enum `{}` no tiene la variante `{}`", o, name));
                            Type::Dyn
                        }
                    };
                }
                if self.modules.contains(o) {
                    return Type::Dyn;
                }
            }
        }
        let t = self.infer(obj);
        match self.resolve(&t) {
            Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
            Type::Con(n, args) => match self.structs.get(&n).cloned() {
                Some(info) => match info.fields.iter().find(|(f, _)| f == name) {
                    Some((_, ft)) => {
                        let map: HashMap<String, Type> = info
                            .generics
                            .iter()
                            .cloned()
                            .zip(args.iter().cloned())
                            .collect();
                        subst_names(ft, &map)
                    }
                    None => {
                        self.err(format!("el struct `{}` no tiene el campo `{}`", n, name));
                        Type::Dyn
                    }
                },
                None => {
                    if n.contains('.') {
                        Type::Dyn
                    } else {
                        self.err(format!(
                            "el tipo `{}` no tiene campos (se accedió a `{}`)",
                            n, name
                        ));
                        Type::Dyn
                    }
                }
            },
            Type::Fn(..) => {
                self.err(format!(
                    "una función no tiene campos (se accedió a `{}`)",
                    name
                ));
                Type::Dyn
            }
        }
    }

    pub(super) fn try_expr(&mut self, inner: &Expr) -> Type {
        let t = self.infer(inner);
        let ret = self.resolve(&self.ret.clone());
        match self.resolve(&t) {
            Type::Con(n, a) if n == "Result" && a.len() == 2 => match ret {
                Type::Con(rn, ra) if rn == "Result" && ra.len() == 2 => {
                    if !self.unify(&a[1], &ra[1]) {
                        let src = self.head(&a[1]);
                        let dst = self.head(&ra[1]);
                        let rustc_must_verify_from = self.external_rust_types.contains(&src)
                            && self.external_rust_types.contains(&dst);
                        let source_type = self.resolve(&a[1]);
                        let destination_type = self.resolve(&ra[1]);
                        if !self
                            .from_impls
                            .contains_key(&(source_type, destination_type))
                            && !rustc_must_verify_from
                        {
                            self.err(format!(
                                "`?` no puede convertir el error `{}` en `{}`: falta `impl From[{}] for {}`",
                                src, dst, src, dst
                            ));
                        }
                    }
                    a[0].clone()
                }
                Type::Dyn | Type::Var(_) => a[0].clone(),
                other => {
                    let s = self.show(&other);
                    self.err(format!(
                        "`?` solo se puede usar en funciones que devuelven Result, pero esta devuelve `{}`",
                        s
                    ));
                    a[0].clone()
                }
            },
            Type::Con(n, a) if n == "Option" && a.len() == 1 => match ret {
                Type::Con(rn, _) if rn == "Option" => a[0].clone(),
                Type::Dyn | Type::Var(_) => a[0].clone(),
                other => {
                    let s = self.show(&other);
                    self.err(format!(
                        "`?` sobre un Option solo se puede usar en funciones que devuelven Option, pero esta devuelve `{}`",
                        s
                    ));
                    a[0].clone()
                }
            },
            Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
            other => {
                let s = self.show(&other);
                self.err(format!(
                    "`?` se aplica a un Result o un Option, pero el valor es `{}`",
                    s
                ));
                Type::Dyn
            }
        }
    }

    // ---------- llamadas ----------
}
