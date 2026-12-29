use super::*;

impl Gen {
    pub(super) fn gen_match(&mut self, scrutinee: &Expr, arms: &[Arm], tail: bool) -> R<()> {
        let sv = self.expr(scrutinee, None)?;
        let sty = sv.ty.clone();
        let tmp = self.fresh();
        let ct = self.cty(&sty);
        self.line("{");
        self.indent += 1;
        self.scopes.push(Scope::default());
        self.line(&format!("{} {} = {};", ct, tmp, sv.c));
        let owned_temp = sv.k == K::Temp && self.droppable(&sty);
        let flag = if owned_temp {
            let d = format!("d_{}", tmp);
            self.line(&format!("bool {} = true;", d));
            Flag::Owned(d)
        } else {
            Flag::None
        };
        self.declare(
            &format!("%{}", tmp),
            Local {
                c: tmp.clone(),
                ty: sty.clone(),
                is_ptr: false,
                flag,
            },
        );
        let mut first = true;
        for arm in arms {
            let (conds, binds) = self.pattern(&arm.pattern, &tmp, &sty)?;
            let cond = if conds.is_empty() {
                "1".to_string()
            } else {
                conds.join(" && ")
            };
            if first {
                self.line(&format!("if ({}) {{", cond));
                first = false;
            } else {
                self.line(&format!("}} else if ({}) {{", cond));
            }
            self.indent += 1;
            self.scopes.push(Scope::default());
            for (name, cexpr, ty) in binds {
                let bct = self.cty(&ty);
                let c = format!("v_{}", name);
                self.line(&format!("{} {} = {};", bct, c, cexpr));
                self.line(&format!("(void){};", c));
                let bflag = if self.droppable(&ty) {
                    Flag::Borrowed
                } else {
                    Flag::None
                };
                self.declare(
                    &name,
                    Local {
                        c,
                        ty,
                        is_ptr: false,
                        flag: bflag,
                    },
                );
            }
            self.block_stmts(&arm.body, tail)?;
            self.scopes.pop();
            self.indent -= 1;
        }
        if !first {
            self.line("}");
        }
        let idx = self.scopes.len() - 1;
        for d in self.drops_of_scope(idx) {
            self.line(&d);
        }
        self.scopes.pop();
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    /// Condiciones C y ligaduras (nombre, expresión C, tipo) de un patrón.
    pub(super) fn pattern(&mut self, p: &Pattern, val: &str, ty: &Ty) -> R<PatternResult> {
        match p {
            Pattern::Wildcard => Ok((vec![], vec![])),
            Pattern::Lit(l) => {
                let cond = match (l, ty) {
                    (Literal::Int(v), Ty::Int) => format!("{} == INT64_C({})", val, v),
                    (Literal::Bool(true), Ty::Bool) => val.to_string(),
                    (Literal::Bool(false), Ty::Bool) => format!("!{}", val),
                    (Literal::Str(s), Ty::Str) => format!("lg_str_eq({}, {})", val, c_str(s)),
                    _ => return self.err("patrón literal no soportado para este tipo"),
                };
                Ok((vec![cond], vec![]))
            }
            Pattern::Bind(n) => {
                if is_upper(n) {
                    self.variant_pattern(n, &[], val, ty)
                } else {
                    Ok((vec![], vec![(n.clone(), val.to_string(), ty.clone())]))
                }
            }
            Pattern::Variant { name, args } => self.variant_pattern(name, args, val, ty),
        }
    }

    pub(super) fn variant_pattern(
        &mut self,
        name: &str,
        args: &[Pattern],
        val: &str,
        ty: &Ty,
    ) -> R<PatternResult> {
        match ty {
            Ty::Option(inner) => match (name, args.len()) {
                ("Some", 1) => {
                    let (mut c, b) = self.pattern(&args[0], &format!("{}.value", val), inner)?;
                    c.insert(0, format!("{}.is_some", val));
                    Ok((c, b))
                }
                ("None", 0) => Ok((vec![format!("!{}.is_some", val)], vec![])),
                _ => self.err(format!("patrón `{}` inválido para un Option", name)),
            },
            Ty::Result(t, e) => match (name, args.len()) {
                ("Ok", 1) => {
                    let (mut c, b) = self.pattern(&args[0], &format!("{}.as.ok_v", val), t)?;
                    c.insert(0, format!("{}.ok", val));
                    Ok((c, b))
                }
                ("Err", 1) => {
                    let (mut c, b) = self.pattern(&args[0], &format!("{}.as.err_v", val), e)?;
                    c.insert(0, format!("!{}.ok", val));
                    Ok((c, b))
                }
                _ => self.err(format!("patrón `{}` inválido para un Result", name)),
            },
            Ty::Enum(en) => {
                let variants = self.enums.get(en).cloned().unwrap_or_default();
                let tys = match variants.iter().find(|(v, _)| v == name) {
                    Some((_, t)) => t.clone(),
                    None => {
                        return self
                            .err(format!("el enum `{}` no tiene la variante `{}`", en, name))
                    }
                };
                if tys.len() != args.len() {
                    return self.err(format!(
                        "la variante `{}` tiene {} campo(s), pero el patrón usa {}",
                        name,
                        tys.len(),
                        args.len()
                    ));
                }
                let mut conds = vec![format!("{}.tag == lg_{}_T_{}", val, en, name)];
                let mut binds = Vec::new();
                for (i, (a, t)) in args.iter().zip(tys.iter()).enumerate() {
                    let (c, b) = self.pattern(a, &format!("{}.as.{}.f{}", val, name, i), t)?;
                    conds.extend(c);
                    binds.extend(b);
                }
                Ok((conds, binds))
            }
            _ => self.err(format!("patrón `{}` no soportado para este tipo", name)),
        }
    }
}
