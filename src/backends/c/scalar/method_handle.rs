use super::*;

impl Gen {
    pub(super) fn method_call_handle(&mut self, ov: Val, name: &str, args: &[Arg]) -> R<Val> {
        let ot = ov.ty.clone();
        match &ot {
            Ty::Handle(h) => match (h.as_str(), name) {
                ("Listener", "accept") => {
                    if !args.is_empty() {
                        return self.err("`accept` no recibe argumentos");
                    }
                    let rty = Ty::Result(
                        Box::new(Ty::Handle("Conn".to_string())),
                        Box::new(Ty::Error),
                    );
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Conn o_; lg_Error e_; if (lg_net_accept({l}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            l = n[0]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                ("Conn", "read_request") => {
                    if !args.is_empty() {
                        return self.err("`read_request` no recibe argumentos");
                    }
                    let req = Ty::Struct("Request".to_string());
                    self.cty(&req);
                    let rty = Ty::Result(Box::new(req), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_str m_, p_, h_, b_; lg_Error e_; if (lg_net_read_request({c}, &m_, &p_, &h_, &b_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = ((lg_Request){{ .f_method = m_, .f_path = p_, .f_body = b_, .f_headers = h_ }}); }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            c = n[0]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                ("Conn", "respond") => {
                    if args.len() != 2 {
                        return self.err("`respond` recibe un código de estado y el cuerpo");
                    }
                    let s = self.expr(&args[0].value, Some(&Ty::Int))?;
                    let b = self.expr(&args[1].value, Some(&Ty::Str))?;
                    let rty = Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov, s, b], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Error e_; if (lg_net_respond({c}, {s}, {b}, &e_)) {{ {t}.ok = true; {t}.as.ok_v = 0; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            c = n[0],
                            s = n[1],
                            b = n[2]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                ("Conn", "respond_with") => {
                    if args.len() != 3 {
                        return self
                            .err("`respond_with` recibe estado, tipo de contenido y cuerpo");
                    }
                    let s = self.expr(&args[0].value, Some(&Ty::Int))?;
                    let ct = self.expr(&args[1].value, Some(&Ty::Str))?;
                    let b = self.expr(&args[2].value, Some(&Ty::Str))?;
                    let rty = Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov, s, ct, b], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Error e_; if (lg_net_respond_with({c}, {s}, {ct}, {b}, &e_)) {{ {t}.ok = true; {t}.as.ok_v = 0; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            c = n[0],
                            s = n[1],
                            ct = n[2],
                            b = n[3]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                _ => self.err(format!("método no soportado en `{}`: `{}`", h, name)),
            },
            _ => unreachable!(),
        }
    }
}
