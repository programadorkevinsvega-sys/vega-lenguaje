use super::*;

impl Tc {
    pub(super) fn fresh(&mut self) -> Type {
        self.subst.push(None);
        Type::Var(self.subst.len() - 1)
    }

    pub(super) fn resolve(&self, t: &Type) -> Type {
        let mut cur = t.clone();
        while let Type::Var(i) = cur {
            match &self.subst[i] {
                Some(next) => cur = next.clone(),
                None => break,
            }
        }
        cur
    }

    /// Resuelve también variables que aparecen dentro de contenedores y
    /// funciones. Los hechos exportados al lowering deben ser snapshots finales,
    /// no conservar variables que ya se unificaron en el contexto de retorno.
    pub(super) fn resolve_deep(&self, ty: &Type) -> Type {
        match self.resolve(ty) {
            Type::Con(name, args) => Type::Con(
                name,
                args.iter().map(|arg| self.resolve_deep(arg)).collect(),
            ),
            Type::Fn(params, result) => Type::Fn(
                params
                    .iter()
                    .map(|param| self.resolve_deep(param))
                    .collect(),
                Box::new(self.resolve_deep(&result)),
            ),
            other => other,
        }
    }

    pub(super) fn occurs(&self, v: usize, t: &Type) -> bool {
        match self.resolve(t) {
            Type::Var(i) => i == v,
            Type::Con(_, a) => a.iter().any(|x| self.occurs(v, x)),
            Type::Fn(ps, r) => ps.iter().any(|x| self.occurs(v, x)) || self.occurs(v, &r),
            _ => false,
        }
    }

    pub(super) fn unify(&mut self, a: &Type, b: &Type) -> bool {
        let a = self.resolve(a);
        let b = self.resolve(b);
        match (&a, &b) {
            (Type::Dyn, _) | (_, Type::Dyn) => true,
            (Type::Never, _) | (_, Type::Never) => true,
            (Type::Var(i), Type::Var(j)) if i == j => true,
            (Type::Var(i), t) | (t, Type::Var(i)) => {
                if self.occurs(*i, t) {
                    false
                } else {
                    self.subst[*i] = Some(t.clone());
                    true
                }
            }
            (Type::Con(n1, a1), Type::Con(n2, a2)) => {
                if n1 != n2 || a1.len() != a2.len() {
                    return false;
                }
                for (x, y) in a1.iter().zip(a2.iter()) {
                    if !self.unify(x, y) {
                        return false;
                    }
                }
                true
            }
            (Type::Fn(p1, r1), Type::Fn(p2, r2)) => {
                if p1.len() != p2.len() {
                    return false;
                }
                for (x, y) in p1.iter().zip(p2.iter()) {
                    if !self.unify(x, y) {
                        return false;
                    }
                }
                self.unify(r1, r2)
            }
            _ => false,
        }
    }

    pub(super) fn show(&self, t: &Type) -> String {
        match self.resolve(t) {
            Type::Con(n, a) => {
                if a.is_empty() {
                    n
                } else {
                    let parts: Vec<String> = a.iter().map(|x| self.show(x)).collect();
                    format!("{}[{}]", n, parts.join(", "))
                }
            }
            Type::Fn(ps, r) => {
                let parts: Vec<String> = ps.iter().map(|x| self.show(x)).collect();
                format!("fn({}) -> {}", parts.join(", "), self.show(&r))
            }
            Type::Var(_) => "?".to_string(),
            Type::Never => "Never".to_string(),
            Type::Dyn => "dyn".to_string(),
        }
    }

    pub(super) fn expect(&mut self, actual: &Type, expected: &Type, what: &str) -> bool {
        if self.unify(actual, expected) {
            true
        } else {
            let msg = format!(
                "{}: se esperaba `{}`, pero es `{}`",
                what,
                self.show(expected),
                self.show(actual)
            );
            self.err(msg);
            false
        }
    }

    pub(super) fn is_unit(&self, t: &Type) -> bool {
        matches!(self.resolve(t), Type::Con(n, a) if n == "Unit" && a.is_empty())
    }

    pub(super) fn head(&self, t: &Type) -> String {
        match self.resolve(t) {
            Type::Con(n, _) => n,
            _ => "?".to_string(),
        }
    }

    // ---------- ámbitos ----------
}
