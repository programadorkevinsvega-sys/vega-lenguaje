use super::*;

impl Tc {
    pub(super) fn check_pattern(&mut self, p: &Pattern, ty: &Type) {
        match p {
            Pattern::Wildcard => {}
            Pattern::Bind(n) => {
                if is_upper(n) {
                    self.check_variant_pattern(n, &[], ty);
                } else {
                    self.declare(n, ty.clone());
                }
            }
            Pattern::Lit(l) => {
                let lt = match l {
                    Literal::Int(_) => con0("Int"),
                    Literal::Float(_) => con0("Float"),
                    Literal::Str(_) => con0("String"),
                    Literal::Bool(_) => con0("Bool"),
                };
                self.expect(&lt, ty, "patrón literal");
            }
            Pattern::Variant { name, args } => self.check_variant_pattern(name, args, ty),
        }
    }

    pub(super) fn check_variant_pattern(&mut self, name: &str, args: &[Pattern], ty: &Type) {
        let hint = match self.resolve(ty) {
            Type::Con(n, _) => Some(n),
            _ => None,
        };
        let found = self.find_variant(name, hint.as_deref());
        let (en, idx) = match found {
            Some(x) => x,
            None => {
                self.err(format!(
                    "variante desconocida o ambigua en el patrón: `{}`",
                    name
                ));
                for a in args {
                    self.check_pattern(a, &Type::Dyn);
                }
                return;
            }
        };
        let info = match self.enums.get(&en).cloned() {
            Some(i) => i,
            None => return,
        };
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
        let et = Type::Con(en.clone(), vars);
        if !self.unify(&et, ty) {
            let msg = format!(
                "el patrón `{}` es de tipo `{}`, pero se compara con `{}`",
                name,
                self.show(&et),
                self.show(ty)
            );
            self.err(msg);
        }
        if payload.len() != args.len() {
            self.err(format!(
                "la variante `{}` tiene {} campo(s), pero el patrón usa {}",
                name,
                payload.len(),
                args.len()
            ));
            for a in args {
                self.check_pattern(a, &Type::Dyn);
            }
        } else {
            for (a, pt) in args.iter().zip(payload.iter()) {
                self.check_pattern(a, pt);
            }
        }
    }

    pub(super) fn find_variant(&self, name: &str, hint: Option<&str>) -> Option<(String, usize)> {
        let owners = self.variants.get(name)?;
        let en = match hint {
            Some(h) if owners.iter().any(|o| o == h) => h.to_string(),
            _ => {
                if owners.len() == 1 {
                    owners[0].clone()
                } else {
                    return None;
                }
            }
        };
        let idx = self
            .enums
            .get(&en)?
            .variants
            .iter()
            .position(|(v, _)| v == name)?;
        Some((en, idx))
    }

    pub(super) fn check_exhaustive(&mut self, st: &Type, arms: &[Arm]) {
        let catch_all = arms.iter().any(|a| match &a.pattern {
            Pattern::Wildcard => true,
            Pattern::Bind(n) => !is_upper(n),
            _ => false,
        });
        if catch_all {
            return;
        }
        let (n, _) = match self.resolve(st) {
            Type::Con(n, a) => (n, a),
            _ => return,
        };
        if let Some(info) = self.enums.get(&n).cloned() {
            let mut covered: HashSet<String> = HashSet::new();
            for a in arms {
                match &a.pattern {
                    Pattern::Variant { name, .. } => {
                        covered.insert(name.clone());
                    }
                    Pattern::Bind(b) if is_upper(b) => {
                        covered.insert(b.clone());
                    }
                    _ => {}
                }
            }
            let missing: Vec<String> = info
                .variants
                .iter()
                .map(|(v, _)| v.clone())
                .filter(|v| !covered.contains(v))
                .collect();
            if !missing.is_empty() {
                self.err(format!(
                    "`match` no exhaustivo sobre `{}`: faltan {}",
                    n,
                    missing.join(", ")
                ));
            }
        } else if n == "Bool" {
            let mut vals: HashSet<bool> = HashSet::new();
            for a in arms {
                if let Pattern::Lit(Literal::Bool(b)) = &a.pattern {
                    vals.insert(*b);
                }
            }
            if vals.len() < 2 {
                self.err(
                    "`match` sobre `Bool` debe cubrir `true` y `false` o tener un brazo `_`"
                        .to_string(),
                );
            }
        } else if !arms.is_empty() {
            self.err(format!("`match` sobre `{}` necesita un brazo `_`", n));
        }
    }

    // ---------- expresiones ----------
}
