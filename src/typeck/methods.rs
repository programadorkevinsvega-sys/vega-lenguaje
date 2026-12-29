use super::*;

impl Tc {
    pub(super) fn method_call(&mut self, obj: &Expr, name: &str, args: &[Arg]) -> Type {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() {
                if self.enums.contains_key(o) {
                    return match self.variant_value(name, Some(o.as_str())) {
                        Some(Type::Fn(ps, r)) => self.apply(name, &ps, *r, args),
                        Some(other) => {
                            self.err(format!(
                                "la variante `{}` no tiene datos y no se puede llamar",
                                name
                            ));
                            self.infer_args(args);
                            other
                        }
                        None => {
                            self.err(format!("el enum `{}` no tiene la variante `{}`", o, name));
                            self.infer_args(args);
                            Type::Dyn
                        }
                    };
                }
                if self.modules.contains(o) {
                    if let Some(info) = self
                        .external_fns
                        .get(&(o.clone(), name.to_string()))
                        .cloned()
                    {
                        return self.call_fn(name, &info, args);
                    }
                    if let Some(contract) =
                        self.contracts.function(&format!("{}.{}", o, name)).cloned()
                    {
                        let params = contract
                            .params
                            .iter()
                            .map(|param| self.lower_here(param))
                            .collect::<Vec<_>>();
                        let ret = self.lower_here(&contract.ret);
                        return self.apply(name, &params, ret, args);
                    }
                    if let Some((ps, ret)) = std_module_fn(o, name) {
                        return self.apply(name, &ps, ret, args);
                    }
                    self.infer_args(args);
                    return Type::Dyn;
                }
                if self.structs.contains_key(o) {
                    let info = self.methods.get(o).and_then(|m| m.get(name)).cloned();
                    return match info {
                        Some(i) => self.call_fn(name, &i, args),
                        None => {
                            self.err(format!("el tipo `{}` no tiene la función `{}`", o, name));
                            self.infer_args(args);
                            Type::Dyn
                        }
                    };
                }
                if self.type_names.contains(o) {
                    self.infer_args(args);
                    return Type::Dyn;
                }
            }
        }

        let rt = self.infer(obj);
        let r = self.resolve(&rt);
        match &r {
            Type::Con(n, targs) => {
                if let Some(contract) = self.contracts.method(n, name).cloned() {
                    let params = contract
                        .params
                        .iter()
                        .map(|param| self.lower_here(param))
                        .collect::<Vec<_>>();
                    let ret = self.lower_here(&contract.ret);
                    return self.apply(name, &params, ret, args);
                }
                if let Some(info) = self.methods.get(n).and_then(|m| m.get(name)).cloned() {
                    return self.call_fn(name, &info, args);
                }
                // Cotas del genérico actual y traits implementados por el tipo
                let mut candidates: Vec<String> = self.bounds.get(n).cloned().unwrap_or_default();
                for (tr, ty) in &self.trait_impls {
                    if ty == n {
                        candidates.push(tr.clone());
                    }
                }
                for tr in candidates {
                    let found = self
                        .traits
                        .get(&tr)
                        .and_then(|m| m.get(name))
                        .map(|(info, _)| info.clone());
                    if let Some(info) = found {
                        return self.call_fn(name, &info, args);
                    }
                }
                if let Some((ps, ret)) = builtin_method(n, targs, name) {
                    return self.apply(name, &ps, ret, args);
                }
                if BUILTIN_TYPES.contains(&n.as_str()) || n.contains('.') || n == "Error" {
                    self.infer_args(args);
                    return Type::Dyn;
                }
                self.err(format!("el tipo `{}` no tiene el método `{}`", n, name));
                self.infer_args(args);
                Type::Dyn
            }
            _ => {
                self.infer_args(args);
                Type::Dyn
            }
        }
    }
}
