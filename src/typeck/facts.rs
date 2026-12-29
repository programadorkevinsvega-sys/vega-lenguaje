use super::*;

impl Tc {
    pub(super) fn classify(&self, t: &Type) -> VarKind {
        match self.resolve(t) {
            Type::Con(n, args) => {
                if COPY_NAMES.contains(&n.as_str()) || self.copy_types.contains(&n) {
                    return VarKind::Copy;
                }
                if n == "Option" || n == "Result" {
                    let kinds: Vec<VarKind> = args.iter().map(|a| self.classify(a)).collect();
                    if kinds.iter().all(|k| *k == VarKind::Copy) {
                        return VarKind::Copy;
                    }
                    if kinds.contains(&VarKind::Unknown) {
                        return VarKind::Unknown;
                    }
                    return VarKind::Owned;
                }
                if self.external_types.contains(&n) {
                    return VarKind::Owned;
                }
                if n.contains('.') {
                    return VarKind::Unknown;
                }
                if args.is_empty() && self.cur_generics.contains(&n) {
                    let is_copy = self
                        .bounds
                        .get(&n)
                        .is_some_and(|b| b.iter().any(|x| x == "Copy"));
                    return if is_copy {
                        VarKind::Copy
                    } else {
                        VarKind::Owned
                    };
                }
                VarKind::Owned
            }
            _ => VarKind::Unknown,
        }
    }

    /// Vuelca al resultado final los tipos de las variables de una función.
    pub(super) fn flush_facts(&mut self, label: &str) {
        let decls = std::mem::take(&mut self.decls);
        for (name, ty) in decls {
            let resolved_type = self.resolve_deep(&ty);
            let kind = self.classify(&resolved_type);
            let head = match &resolved_type {
                Type::Con(n, _) => n.clone(),
                _ => "?".to_string(),
            };
            let key = (label.to_string(), name);
            match self.facts.kinds.get(&key).copied() {
                Some(old) if old != kind => {
                    self.facts.kinds.insert(key.clone(), VarKind::Unknown);
                }
                Some(_) => {}
                None => {
                    self.facts.kinds.insert(key.clone(), kind);
                }
            }
            match self.facts.heads.get(&key).cloned() {
                Some(old) if old != head => {
                    self.facts.heads.insert(key.clone(), "?".to_string());
                }
                Some(_) => {}
                None => {
                    self.facts.heads.insert(key.clone(), head);
                }
            }
            match self.facts.variable_types.get(&key) {
                Some(old) if old != &resolved_type => {
                    self.facts.variable_types.insert(key, Type::Dyn);
                }
                Some(_) => {}
                None => {
                    self.facts.variable_types.insert(key, resolved_type);
                }
            }
        }
    }

    pub(super) fn resolve_expression_facts(&mut self) {
        let resolved = self
            .facts
            .expression_types
            .iter()
            .map(|(key, ty)| (*key, self.resolve_deep(ty)))
            .collect();
        self.facts.expression_types = resolved;

        let resolved = self
            .facts
            .expected_argument_types
            .iter()
            .map(|(key, ty)| (*key, self.resolve_deep(ty)))
            .collect();
        self.facts.expected_argument_types = resolved;

        self.facts.expression_kinds = self
            .facts
            .expression_types
            .iter()
            .map(|(key, ty)| (*key, self.classify(ty)))
            .collect();
        self.facts.expected_argument_kinds = self
            .facts
            .expected_argument_types
            .iter()
            .map(|(key, ty)| (*key, self.classify(ty)))
            .collect();
    }
}
