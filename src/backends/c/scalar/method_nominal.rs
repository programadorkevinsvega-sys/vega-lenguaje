use super::*;

impl Gen {
    pub(super) fn method_call_nominal(&mut self, ov: Val, name: &str, args: &[Arg]) -> R<Val> {
        let ot = ov.ty.clone();
        match &ot {
            Ty::Struct(tn) | Ty::Enum(tn) => {
                if let Some(def) = self.pick_method(tn, name) {
                    if !def.has_self {
                        return self.err(format!(
                            "`{}.{}` es una función asociada, no un método",
                            tn, name
                        ));
                    }
                    return self.call_def(&def, Some(ov), args);
                }
                if tn == "Request" && name == "header" {
                    if args.len() != 1 {
                        return self.err("`header` recibe el nombre de la cabecera");
                    }
                    let nv = self.expr(&args[0].value, Some(&Ty::Str))?;
                    let oty = Ty::Option(Box::new(Ty::Str));
                    let oc = self.cty(&oty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov, nv], &oty, |n| {
                        format!(
                            "({{ {oc} {t}; memset(&{t}, 0, sizeof {t}); lg_str o_; if (lg_net_header({r}.f_headers, {nm}, &o_)) {{ {t}.is_some = true; {t}.value = o_; }} {t}; }})",
                            r = n[0],
                            nm = n[1]
                        )
                    });
                    return Ok(self.fresh_val(c, oty));
                }
                if name == "clone" && args.is_empty() {
                    return self.clone_value(ov);
                }
                self.err(format!("el tipo `{}` no tiene el método `{}`", tn, name))
            }
            Ty::Str => match name {
                "len" => {
                    let c = self.borrow_all(vec![ov], &Ty::Int, |n| format!("{}.len", n[0]));
                    Ok(self.stat(c, Ty::Int))
                }
                "is_empty" => {
                    let c =
                        self.borrow_all(vec![ov], &Ty::Bool, |n| format!("({}.len == 0)", n[0]));
                    Ok(self.stat(c, Ty::Bool))
                }
                "clone" => self.clone_value(ov),
                "to_int" if args.is_empty() => {
                    let rty = Ty::Result(Box::new(Ty::Int), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); int64_t o_; lg_Error e_; if (lg_str_to_int({s}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            s = n[0]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                "to_int" => self.err("`to_int` no recibe argumentos"),
                _ => self.err(format!("método de texto no soportado: `{}`", name)),
            },
            Ty::ExternHandle(tn) => {
                if name == "clone" && args.is_empty() {
                    return self.clone_value(ov);
                }
                if let Some(def) = self.pick_method(tn, name) {
                    self.call_def(&def, Some(ov), args)
                } else {
                    self.err(format!(
                        "el handle externo {} no declara el método {}",
                        tn, name
                    ))
                }
            }
            _ => unreachable!(),
        }
    }
}
