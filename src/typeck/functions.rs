use super::*;

impl Tc {
    pub(super) fn check_fn(&mut self, f: &FnDecl, self_ty: Option<Type>, label: String) {
        let body = match &f.body {
            Some(b) => b,
            None => return,
        };
        self.cur_fn = label.clone();
        self.cur_line = 0;
        self.decls.clear();
        self.cur_generics = names_of(&f.generics);
        self.bounds = f
            .generics
            .iter()
            .map(|g| {
                (
                    g.name.clone(),
                    g.bounds
                        .iter()
                        .map(|b| b.name.clone())
                        .collect::<Vec<String>>(),
                )
            })
            .collect();
        let generics = self.cur_generics.clone();
        self.ret = match &f.ret {
            Some(t) => self.lower(t, &generics),
            None => unit(),
        };
        self.scopes = vec![HashMap::new()];
        for p in &f.params {
            let t = if p.name == "self" {
                self_ty.clone().unwrap_or(Type::Dyn)
            } else {
                match &p.ty {
                    Some(t) => self.lower(t, &generics),
                    None => Type::Dyn,
                }
            };
            self.declare(&p.name, t);
        }
        let tail = self.block(body);
        let ret = self.ret.clone();
        self.facts
            .return_kinds
            .insert(label.clone(), self.classify(&ret));
        if !self.is_unit(&ret) && !self.unify(&tail, &ret) {
            let msg = if self.is_unit(&tail) {
                format!(
                    "la función debe devolver `{}`, pero no termina devolviendo un valor (falta `return` o una expresión final)",
                    self.show(&ret)
                )
            } else {
                format!(
                    "la función debe devolver `{}`, pero su último valor es `{}`",
                    self.show(&ret),
                    self.show(&tail)
                )
            };
            self.err(msg);
        }
        self.flush_facts(&label);
    }

    // ---------- sentencias ----------

    pub(super) fn block(&mut self, stmts: &[Stmt]) -> Type {
        self.push();
        let mut tail = unit();
        let mut diverged = false;
        for s in stmts {
            let t = self.stmt(s);
            if t == Type::Never {
                diverged = true;
            }
            tail = t;
        }
        self.pop();
        if diverged {
            Type::Never
        } else {
            tail
        }
    }

    pub(super) fn merge_tails(&mut self, tails: Vec<Type>) -> Type {
        let mut result: Option<Type> = None;
        for t in tails {
            if t == Type::Never {
                continue;
            }
            if let Some(r) = result.clone() {
                if !self.unify(&r, &t) {
                    return unit();
                }
            } else {
                result = Some(t);
            }
        }
        result.unwrap_or(Type::Never)
    }

    pub(super) fn stmt(&mut self, s: &Stmt) -> Type {
        self.cur_line = s.line;
        match &s.kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                let vt = self.infer(value);
                let t = match ty {
                    Some(a) => {
                        let l = self.lower_here(a);
                        self.expect(&vt, &l, &format!("declaración de `{}`", name));
                        l
                    }
                    None => vt,
                };
                self.declare(name, t);
                unit()
            }
            StmtKind::Assign { target, value } => {
                let vt = self.infer(value);
                match target {
                    Expr::Name(n) => match self.lookup(n) {
                        Some(t) => {
                            self.expect(&vt, &t, &format!("asignación a `{}`", n));
                        }
                        None => self.declare(n, vt),
                    },
                    other => {
                        let tt = self.infer(other);
                        self.expect(&vt, &tt, "asignación");
                    }
                }
                unit()
            }
            StmtKind::Return(v) => {
                let vt = match v {
                    Some(e) => self.infer(e),
                    None => unit(),
                };
                let r = self.ret.clone();
                self.expect(&vt, &r, "valor de `return`");
                Type::Never
            }
            StmtKind::Break | StmtKind::Continue => Type::Never,
            StmtKind::Expr(e) => self.infer(e),
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut tails = Vec::new();
                for (cond, body) in branches {
                    let ct = self.infer(cond);
                    self.expect(&ct, &con0("Bool"), "condición del `if`");
                    tails.push(self.block(body));
                }
                match else_body {
                    Some(b) => {
                        tails.push(self.block(b));
                        self.merge_tails(tails)
                    }
                    None => unit(),
                }
            }
            StmtKind::While { cond, body } => {
                let ct = self.infer(cond);
                self.expect(&ct, &con0("Bool"), "condición del `while`");
                self.block(body);
                unit()
            }
            StmtKind::For {
                pattern,
                iter,
                body,
                ..
            } => {
                let it = self.infer(iter);
                let elem = match self.resolve(&it) {
                    Type::Con(n, args) if n == "List" && args.len() == 1 => args[0].clone(),
                    _ => Type::Dyn,
                };
                self.push();
                self.check_pattern(pattern, &elem);
                self.block(body);
                self.pop();
                unit()
            }
            StmtKind::Match { scrutinee, arms } => {
                let st = self.infer(scrutinee);
                let mut tails = Vec::new();
                for arm in arms {
                    self.push();
                    self.check_pattern(&arm.pattern, &st);
                    tails.push(self.block(&arm.body));
                    self.pop();
                }
                self.check_exhaustive(&st, arms);
                self.merge_tails(tails)
            }
        }
    }

    // ---------- patrones ----------
}
