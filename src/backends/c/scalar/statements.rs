use super::*;

impl Gen {
    pub(super) fn block_stmts(&mut self, stmts: &[Stmt], tail: bool) -> R<()> {
        self.scopes.push(Scope::default());
        let mut diverges = false;
        for (i, s) in stmts.iter().enumerate() {
            let is_last = i + 1 == stmts.len();
            self.stmt(s, tail && is_last)?;
            if matches!(
                s.kind,
                StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue
            ) {
                diverges = true;
            }
        }
        if !diverges {
            let idx = self.scopes.len() - 1;
            for d in self.drops_of_scope(idx) {
                self.line(&d);
            }
        }
        self.scopes.pop();
        Ok(())
    }

    pub(super) fn stmt(&mut self, s: &Stmt, tail: bool) -> R<()> {
        match &s.kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                let expected = match ty {
                    Some(t) => Some(self.lower(t)?),
                    None => None,
                };
                let v = self.expr(value, expected.as_ref())?;
                let t = match expected {
                    Some(e) => e,
                    None => v.ty.clone(),
                };
                let c = self.consume(v);
                self.local_decl(name, t, c)
            }
            StmtKind::Assign { target, value } => match target {
                Expr::Name(n) => {
                    let existing = self
                        .lookup(n)
                        .map(|l| (l.c.clone(), l.ty.clone(), l.is_ptr, l.flag.clone()));
                    match existing {
                        Some((c, ty, is_ptr, flag)) => {
                            let v = self.expr(value, Some(&ty))?;
                            let nv = self.consume(v);
                            let lhs = if is_ptr { format!("(*{})", c) } else { c };
                            self.assign_place(&lhs, &ty, nv, Some(&flag));
                            Ok(())
                        }
                        None => {
                            let v = self.expr(value, None)?;
                            let t = v.ty.clone();
                            let c = self.consume(v);
                            self.local_decl(n, t, c)
                        }
                    }
                }
                Expr::Index { obj, index } => self.assign_index(obj, index, value),
                other => {
                    let tv = self.expr(other, None)?;
                    let v = self.expr(value, Some(&tv.ty))?;
                    let nv = self.consume(v);
                    self.assign_place(&tv.c, &tv.ty, nv, None);
                    Ok(())
                }
            },
            StmtKind::Return(v) => {
                match v {
                    Some(e) => {
                        let ret = self.cur_ret.clone();
                        let val = self.expr(e, Some(&ret))?;
                        let c = self.consume(val);
                        self.emit_return(Some(c));
                    }
                    None => self.emit_return(None),
                }
                Ok(())
            }
            StmtKind::Break => {
                let idx = match self.loop_stack.last() {
                    Some(i) => *i,
                    None => return self.err("`break` fuera de un bucle"),
                };
                for d in self.drops_from(idx) {
                    self.line(&d);
                }
                self.line("break;");
                Ok(())
            }
            StmtKind::Continue => {
                let idx = match self.loop_stack.last() {
                    Some(i) => *i,
                    None => return self.err("`continue` fuera de un bucle"),
                };
                for d in self.drops_from(idx) {
                    self.line(&d);
                }
                self.line("continue;");
                Ok(())
            }
            StmtKind::Expr(e) => {
                if tail && self.cur_ret != Ty::Unit {
                    let ret = self.cur_ret.clone();
                    let v = self.expr(e, Some(&ret))?;
                    let c = self.consume(v);
                    self.emit_return(Some(c));
                } else {
                    let v = self.expr(e, None)?;
                    let tmpdrop = if v.k == K::Temp {
                        self.glue_drop(&v.ty)
                    } else {
                        None
                    };
                    match tmpdrop {
                        Some(df) => {
                            let t = self.fresh();
                            let ct = self.cty(&v.ty);
                            self.line(&format!("{{ {} {} = {}; {}(&{}); }}", ct, t, v.c, df, t));
                        }
                        None => self.line(&format!("(void)({});", v.c)),
                    }
                }
                Ok(())
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let branch_tail = tail && else_body.is_some();
                for (i, (cond, body)) in branches.iter().enumerate() {
                    let cv = self.expr(cond, Some(&Ty::Bool))?;
                    if i == 0 {
                        self.line(&format!("if ({}) {{", cv.c));
                    } else {
                        self.line(&format!("}} else if ({}) {{", cv.c));
                    }
                    self.indent += 1;
                    self.block_stmts(body, branch_tail)?;
                    self.indent -= 1;
                }
                if let Some(eb) = else_body {
                    self.line("} else {");
                    self.indent += 1;
                    self.block_stmts(eb, branch_tail)?;
                    self.indent -= 1;
                }
                self.line("}");
                Ok(())
            }
            StmtKind::While { cond, body } => {
                let cv = self.expr(cond, Some(&Ty::Bool))?;
                self.line(&format!("while ({}) {{", cv.c));
                self.indent += 1;
                let idx = self.scopes.len();
                self.loop_stack.push(idx);
                let r = self.block_stmts(body, false);
                self.loop_stack.pop();
                self.indent -= 1;
                r?;
                self.line("}");
                Ok(())
            }
            StmtKind::For {
                pattern,
                mutable,
                iter,
                body,
            } => self.gen_for(pattern, *mutable, iter, body),
            StmtKind::Match { scrutinee, arms } => self.gen_match(scrutinee, arms, tail),
        }
    }

    /// `for x in xs` (por valor, como vista prestada) y `for x in mut xs`
    /// (con puntero al elemento). Si la lista es un temporal, el bucle la posee
    /// y la libera al terminar (o al salir con return/`?`).
    pub(super) fn gen_for(
        &mut self,
        pattern: &Pattern,
        mutable: bool,
        iter: &Expr,
        body: &[Stmt],
    ) -> R<()> {
        let name = match pattern {
            Pattern::Bind(n) if !is_upper(n) => Some(n.clone()),
            Pattern::Wildcard => None,
            _ => return self.err("`for` solo soporta una variable o `_` como patrón por ahora"),
        };
        let iv = self.expr(iter, None)?;
        let et = match &iv.ty {
            Ty::List(t) => (**t).clone(),
            _ => return self.err("`for` solo itera sobre List por ahora"),
        };
        let lt = iv.ty.clone();
        let lc = self.cty(&lt);
        let ts = self.fresh();
        let ti = self.fresh();
        self.line("{");
        self.indent += 1;
        self.scopes.push(Scope::default());
        self.line(&format!("{} {} = {};", lc, ts, iv.c));
        let flag = if iv.k == K::Temp {
            let d = format!("d_{}", ts);
            self.line(&format!("bool {} = true;", d));
            Flag::Owned(d)
        } else {
            Flag::Borrowed
        };
        self.declare(
            &format!("%{}", ts),
            Local {
                c: ts.clone(),
                ty: lt,
                is_ptr: false,
                flag,
            },
        );
        self.line(&format!(
            "for (int64_t {} = 0; {} < {}.len; {}++) {{",
            ti, ti, ts, ti
        ));
        self.indent += 1;
        self.scopes.push(Scope::default());
        if let Some(n) = &name {
            let ect = self.cty(&et);
            let c = format!("v_{}", n);
            if mutable {
                self.line(&format!("{}* {} = &{}.ptr[{}];", ect, c, ts, ti));
            } else {
                self.line(&format!("{} {} = {}.ptr[{}];", ect, c, ts, ti));
            }
            self.line(&format!("(void){};", c));
            let bflag = if self.droppable(&et) {
                Flag::Borrowed
            } else {
                Flag::None
            };
            self.declare(
                n,
                Local {
                    c,
                    ty: et.clone(),
                    is_ptr: mutable,
                    flag: bflag,
                },
            );
        }
        let idx = self.scopes.len();
        self.loop_stack.push(idx);
        let r = self.block_stmts(body, false);
        self.loop_stack.pop();
        self.scopes.pop();
        self.indent -= 1;
        r?;
        self.line("}");
        let sidx = self.scopes.len() - 1;
        for d in self.drops_of_scope(sidx) {
            self.line(&d);
        }
        self.scopes.pop();
        self.indent -= 1;
        self.line("}");
        Ok(())
    }
}
