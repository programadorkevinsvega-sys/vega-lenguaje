use super::*;

impl Gen {
    /// Llamadas a la librería estándar de confianza (`import fs`). Las funciones
    /// C del runtime usan parámetros de salida; aquí se envuelven en un Result.
    pub(super) fn std_call(&mut self, module: &str, name: &str, args: &[Arg]) -> R<Val> {
        match (module, name) {
            ("fs", "exists") => {
                if args.len() != 1 {
                    return self.err("`fs.exists` recibe una ruta");
                }
                let p = self.expr(&args[0].value, Some(&Ty::Str))?;
                let c = self.borrow_all(vec![p], &Ty::Bool, |n| format!("lg_fs_exists({})", n[0]));
                Ok(self.stat(c, Ty::Bool))
            }
            ("fs", "read_to_string") => {
                if args.len() != 1 {
                    return self.err("`fs.read_to_string` recibe una ruta");
                }
                let p = self.expr(&args[0].value, Some(&Ty::Str))?;
                let rty = Ty::Result(Box::new(Ty::Str), Box::new(Ty::Error));
                let rc = self.cty(&rty);
                let t = self.fresh();
                let c = self.borrow_all(vec![p], &rty, |n| {
                    format!(
                        "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_str o_; lg_Error e_; if (lg_fs_read_to_string({p}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                        p = n[0]
                    )
                });
                Ok(self.fresh_val(c, rty))
            }
            ("fs", "write") => {
                if args.len() != 2 {
                    return self.err("`fs.write` recibe una ruta y el contenido");
                }
                let p = self.expr(&args[0].value, Some(&Ty::Str))?;
                let d = self.expr(&args[1].value, Some(&Ty::Str))?;
                let rty = Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error));
                let rc = self.cty(&rty);
                let t = self.fresh();
                let c = self.borrow_all(vec![p, d], &rty, |n| {
                    format!(
                        "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Error e_; if (lg_fs_write({p}, {d}, &e_)) {{ {t}.ok = true; {t}.as.ok_v = 0; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                        p = n[0],
                        d = n[1]
                    )
                });
                Ok(self.fresh_val(c, rty))
            }
            ("net", "listen") => {
                if args.len() != 2 {
                    return self.err("`net.listen` recibe una dirección IPv4 y un puerto");
                }
                let h = self.expr(&args[0].value, Some(&Ty::Str))?;
                let p = self.expr(&args[1].value, Some(&Ty::Int))?;
                let rty = Ty::Result(
                    Box::new(Ty::Handle("Listener".to_string())),
                    Box::new(Ty::Error),
                );
                let rc = self.cty(&rty);
                let t = self.fresh();
                let c = self.borrow_all(vec![h, p], &rty, |n| {
                    format!(
                        "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Listener o_; lg_Error e_; if (lg_net_listen({h}, {p}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                        h = n[0],
                        p = n[1]
                    )
                });
                Ok(self.fresh_val(c, rty))
            }
            _ => self.err(format!(
                "`{}.{}` no existe en la librería estándar de confianza",
                module, name
            )),
        }
    }

    pub(super) fn pick_method(&self, tn: &str, name: &str) -> Option<FnDef> {
        match self.methods.get(&(tn.to_string(), name.to_string())) {
            Some(v) if !v.is_empty() => Some(v[0].clone()),
            _ => None,
        }
    }
}
