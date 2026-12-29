use super::*;

impl Gen {
    pub(super) fn expr(&mut self, e: &Expr, expected: Option<&Ty>) -> R<Val> {
        match e {
            Expr::Lit(l) => Ok(match l {
                Literal::Int(v) => self.stat(format!("INT64_C({})", v), Ty::Int),
                Literal::Float(v) => self.stat(format!("{:?}", v), Ty::Float),
                Literal::Str(s) => self.stat(c_str(s), Ty::Str),
                Literal::Bool(b) => self.stat(b.to_string(), Ty::Bool),
            }),
            Expr::Name(n) => {
                let found = self
                    .lookup(n)
                    .map(|l| (l.c.clone(), l.is_ptr, l.ty.clone()));
                if let Some((c, is_ptr, ty)) = found {
                    let c = if is_ptr { format!("(*{})", c) } else { c };
                    let k = if self.droppable(&ty) {
                        K::Var(n.clone())
                    } else {
                        K::Static
                    };
                    return Ok(Val { c, ty, k });
                }
                self.bare_name(n, expected)
            }
            Expr::Unary { op, expr } => {
                let v = self.expr(expr, None)?;
                match op {
                    UnOp::Neg => Ok(self.stat(format!("(-{})", v.c), v.ty)),
                    UnOp::Not => Ok(self.stat(format!("(!{})", v.c), Ty::Bool)),
                }
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
            Expr::Call { callee, args } => self.call(callee, args, expected),
            Expr::Field { obj, name } => self.field(obj, name),
            Expr::Try(inner) => self.try_expr(inner),
            Expr::Index { obj, index } => {
                let ov = self.expr(obj, None)?;
                let map_info = match &ov.ty {
                    Ty::Map(k, v) => Some(((**k).clone(), (**v).clone())),
                    _ => None,
                };
                if let Some((kt, vt)) = map_info {
                    let kv = self.expr(index, Some(&kt))?;
                    let mc = self.cty(&ov.ty);
                    if ov.k == K::Temp && self.droppable(&vt) {
                        return self.err(
                            "indexar un mapa temporal con valores con memoria propia no está soportado; asígnalo primero a una variable",
                        );
                    }
                    let kind = if self.droppable(&vt) {
                        K::Alias
                    } else {
                        K::Static
                    };
                    let c = self.borrow_all(vec![ov, kv], &vt, |n| {
                        format!("(*{}_at({}, {}))", mc, n[0], n[1])
                    });
                    return Ok(Val { c, ty: vt, k: kind });
                }
                let et = match &ov.ty {
                    Ty::List(t) => (**t).clone(),
                    _ => return self.err("indexación: solo se soporta sobre List"),
                };
                let iv = self.expr(index, Some(&Ty::Int))?;
                let lc = self.cty(&ov.ty);
                if ov.k == K::Temp {
                    if self.droppable(&et) {
                        return self.err(
                            "indexar una lista temporal con elementos con memoria propia no está soportado; asígnala primero a una variable",
                        );
                    }
                    let c = self.borrow_all(vec![ov, iv], &et, |n| {
                        format!("(*{}_at({}, {}))", lc, n[0], n[1])
                    });
                    return Ok(self.stat(c, et));
                }
                let c = format!("(*{}_at({}, {}))", lc, ov.c, iv.c);
                let k = if self.droppable(&et) {
                    K::Alias
                } else {
                    K::Static
                };
                Ok(Val { c, ty: et, k })
            }
            Expr::Lambda { .. } => self.err("lambdas: aún no soportadas por el backend"),
            Expr::List(items) => self.list_literal(items, expected),
            Expr::Map(pairs) => self.map_literal(pairs, expected),
            Expr::Await(_) => self.err("async/await: aún no soportado por el backend"),
        }
    }

    pub(super) fn list_literal(&mut self, items: &[Expr], expected: Option<&Ty>) -> R<Val> {
        let mut ety: Option<Ty> = match expected {
            Some(Ty::List(t)) => Some((**t).clone()),
            _ => None,
        };
        let mut vals = Vec::new();
        for it in items {
            let v = self.expr(it, ety.as_ref())?;
            if ety.is_none() {
                ety = Some(v.ty.clone());
            }
            vals.push(v);
        }
        let ety =
            match ety {
                Some(t) => t,
                None => return self.err(
                    "no se puede inferir el tipo de una lista vacía; anota el tipo de la variable",
                ),
            };
        let lt = Ty::List(Box::new(ety));
        let lc = self.cty(&lt);
        let t = self.fresh();
        let mut s = format!("({{ {} {} = {}_new(); ", lc, t, lc);
        for v in vals {
            let c = self.consume(v);
            s.push_str(&format!("{}_push(&{}, {}); ", lc, t, c));
        }
        s.push_str(&format!("{}; }})", t));
        Ok(self.fresh_val(s, lt))
    }

    /// `xs[i] = v`: evalúa el valor, libera el elemento anterior y lo reemplaza.
    pub(super) fn assign_index(&mut self, obj: &Expr, index: &Expr, value: &Expr) -> R<()> {
        let ov = self.expr(obj, None)?;
        let map_info = match &ov.ty {
            Ty::Map(k, v) => Some(((**k).clone(), (**v).clone())),
            _ => None,
        };
        if let Some((kt, vt)) = map_info {
            if ov.k == K::Temp {
                return self.err("no se puede asignar por clave en un mapa temporal");
            }
            let mc = self.cty(&ov.ty);
            let kv = self.expr(index, Some(&kt))?;
            let kc = self.consume(kv);
            let v = self.expr(value, Some(&vt))?;
            let vc = self.consume(v);
            self.line(&format!("{}_set(&{}, {}, {});", mc, ov.c, kc, vc));
            return Ok(());
        }
        let et = match &ov.ty {
            Ty::List(t) => (**t).clone(),
            _ => return self.err("asignación por índice: solo se soporta sobre List"),
        };
        if ov.k == K::Temp {
            return self.err("no se puede asignar por índice en una lista temporal");
        }
        let lc = self.cty(&ov.ty);
        let iv = self.expr(index, Some(&Ty::Int))?;
        let v = self.expr(value, Some(&et))?;
        let nv = self.consume(v);
        let ect = self.cty(&et);
        let tn = self.fresh();
        let tp = self.fresh();
        let drop_old = match self.glue_drop(&et) {
            Some(df) => format!("{}({}); ", df, tp),
            None => String::new(),
        };
        self.line(&format!(
            "{{ {} {} = {}; {} *{} = {}_at({}, {}); {}*{} = {}; }}",
            ect, tn, nv, ect, tp, lc, ov.c, iv.c, drop_old, tp, tn
        ));
        Ok(())
    }

    pub(super) fn map_literal(&mut self, pairs: &[(Expr, Expr)], expected: Option<&Ty>) -> R<Val> {
        let (mut kt, mut vt): (Option<Ty>, Option<Ty>) = match expected {
            Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
            _ => (None, None),
        };
        let mut vals = Vec::new();
        for (ke, ve) in pairs {
            let k = self.expr(ke, kt.as_ref())?;
            if kt.is_none() {
                kt = Some(k.ty.clone());
            }
            let v = self.expr(ve, vt.as_ref())?;
            if vt.is_none() {
                vt = Some(v.ty.clone());
            }
            vals.push((k, v));
        }
        let (kt, vt) =
            match (kt, vt) {
                (Some(k), Some(v)) => (k, v),
                _ => return self.err(
                    "no se puede inferir el tipo de un mapa vacío; anota el tipo de la variable",
                ),
            };
        if !matches!(kt, Ty::Int | Ty::Str) {
            return self.err("las claves de un Map deben ser Int o String por ahora");
        }
        let mt = Ty::Map(Box::new(kt), Box::new(vt));
        let mc = self.cty(&mt);
        let t = self.fresh();
        let mut s = format!("({{ {} {} = {}_new(); ", mc, t, mc);
        for (k, v) in vals {
            let kc = self.consume(k);
            let vc = self.consume(v);
            s.push_str(&format!("{}_set(&{}, {}, {}); ", mc, t, kc, vc));
        }
        s.push_str(&format!("{}; }})", t));
        Ok(self.fresh_val(s, mt))
    }
}
