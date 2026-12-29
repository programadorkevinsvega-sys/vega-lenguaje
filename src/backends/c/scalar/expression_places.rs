use super::*;

impl Gen {
    pub(super) fn bare_name(&mut self, n: &str, expected: Option<&Ty>) -> R<Val> {
        if n == "unit" {
            return Ok(self.stat("0".to_string(), Ty::Unit));
        }
        if n == "None" {
            return match expected {
                Some(Ty::Option(t)) => {
                    let ty = Ty::Option(t.clone());
                    let name = self.cty(&ty);
                    Ok(self.fresh_val(format!("(({}){{ .is_some = false }})", name), ty))
                }
                _ => {
                    self.err("no se puede inferir el tipo de `None`; anota el tipo de la variable")
                }
            };
        }
        if let Some(en) = self.find_enum_for_variant(n, expected) {
            if self.enum_templates.contains_key(&en) {
                return self.generic_enum_ctor(&en, n, &[], expected);
            }
            return self.enum_ctor(&en, n, &[]);
        }
        self.err(format!("nombre no soportado por el backend: `{}`", n))
    }

    /// Enum al que pertenece una variante. Si se espera una instancia concreta
    /// de un enum genérico, devuelve esa instancia; si no, la plantilla.
    pub(super) fn find_enum_for_variant(&self, v: &str, expected: Option<&Ty>) -> Option<String> {
        let owners = self.variants.get(v)?;
        if let Some(Ty::Enum(e)) = expected {
            if owners.contains(e) {
                return Some(e.clone());
            }
            if let Some((tpl, _)) = self.instances.get(e) {
                if owners.contains(tpl) {
                    return Some(e.clone());
                }
            }
        }
        if owners.len() == 1 {
            Some(owners[0].clone())
        } else {
            None
        }
    }

    pub(super) fn field(&mut self, obj: &Expr, name: &str) -> R<Val> {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() && self.enum_names.contains(o) {
                return self.enum_ctor(o, name, &[]);
            }
            if self.lookup(o).is_none() && self.enum_templates.contains_key(o) {
                return self.generic_enum_ctor(o, name, &[], None);
            }
        }
        let ov = self.expr(obj, None)?;
        let sn = match &ov.ty {
            Ty::Struct(sn) => sn.clone(),
            _ => {
                return self.err(format!(
                    "acceso al campo `{}` sobre un tipo no soportado",
                    name
                ))
            }
        };
        let fields = self.structs.get(&sn).cloned().unwrap_or_default();
        let ft = match fields.iter().find(|(f, _)| f == name) {
            Some((_, t)) => t.clone(),
            None => return self.err(format!("el struct `{}` no tiene el campo `{}`", sn, name)),
        };
        if self.droppable(&ft) {
            if ov.k == K::Temp {
                return self.err(
                    "no se puede mover un campo con memoria propia fuera de un valor temporal; asígnalo primero a una variable",
                );
            }
            let owner = match &ov.k {
                K::Var(name) => Some(name.clone()),
                K::Field { owner } => Some(owner.clone()),
                _ => None,
            };
            Ok(Val {
                c: format!("{}.f_{}", ov.c, name),
                ty: ft,
                k: owner.map(|owner| K::Field { owner }).unwrap_or(K::Alias),
            })
        } else if ov.k == K::Temp {
            let c = self.borrow_all(vec![ov], &ft, |n| format!("{}.f_{}", n[0], name));
            Ok(self.stat(c, ft))
        } else {
            Ok(self.stat(format!("{}.f_{}", ov.c, name), ft))
        }
    }

    pub(super) fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> R<Val> {
        let l = self.expr(lhs, None)?;
        let r = self.expr(rhs, Some(&l.ty))?;
        let lt = l.ty.clone();
        match op {
            BinOp::And => Ok(self.stat(format!("({} && {})", l.c, r.c), Ty::Bool)),
            BinOp::Or => Ok(self.stat(format!("({} || {})", l.c, r.c), Ty::Bool)),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let sym = match op {
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    _ => ">=",
                };
                match &lt {
                    Ty::Str => match op {
                        BinOp::Eq => {
                            let c = self.borrow_all(vec![l, r], &Ty::Bool, |n| {
                                format!("lg_str_eq({}, {})", n[0], n[1])
                            });
                            Ok(self.stat(c, Ty::Bool))
                        }
                        BinOp::Ne => {
                            let c = self.borrow_all(vec![l, r], &Ty::Bool, |n| {
                                format!("(!lg_str_eq({}, {}))", n[0], n[1])
                            });
                            Ok(self.stat(c, Ty::Bool))
                        }
                        _ => self.err("comparar textos con `<`/`>` no está soportado todavía"),
                    },
                    Ty::Int | Ty::Float | Ty::Bool => {
                        Ok(self.stat(format!("({} {} {})", l.c, sym, r.c), Ty::Bool))
                    }
                    _ => self.err("comparación no soportada para este tipo"),
                }
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => match &lt {
                Ty::Str if op == BinOp::Add => {
                    let c = self.borrow_all(vec![l, r], &Ty::Str, |n| {
                        format!("lg_str_concat({}, {})", n[0], n[1])
                    });
                    Ok(self.fresh_val(c, Ty::Str))
                }
                Ty::Int => {
                    let c = match op {
                        BinOp::Add => format!("({} + {})", l.c, r.c),
                        BinOp::Sub => format!("({} - {})", l.c, r.c),
                        BinOp::Mul => format!("({} * {})", l.c, r.c),
                        BinOp::Div => format!("lg_idiv({}, {})", l.c, r.c),
                        _ => format!("lg_imod({}, {})", l.c, r.c),
                    };
                    Ok(self.stat(c, Ty::Int))
                }
                Ty::Float => {
                    let c = match op {
                        BinOp::Add => format!("({} + {})", l.c, r.c),
                        BinOp::Sub => format!("({} - {})", l.c, r.c),
                        BinOp::Mul => format!("({} * {})", l.c, r.c),
                        BinOp::Div => format!("({} / {})", l.c, r.c),
                        _ => return self.err("`%` no está soportado para Float"),
                    };
                    Ok(self.stat(c, Ty::Float))
                }
                _ => self.err("operación aritmética no soportada para este tipo"),
            },
        }
    }
}
