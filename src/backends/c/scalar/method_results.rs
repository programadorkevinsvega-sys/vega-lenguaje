use super::*;

impl Gen {
    pub(super) fn method_call_results(&mut self, ov: Val, name: &str) -> R<Val> {
        let ot = ov.ty.clone();
        match &ot {
            Ty::Option(inner) => {
                let ct = self.cty(&ot);
                let inner_ty = (**inner).clone();
                match name {
                    "is_some" => {
                        let c =
                            self.borrow_all(vec![ov], &Ty::Bool, |n| format!("{}.is_some", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "is_none" => {
                        let c = self
                            .borrow_all(vec![ov], &Ty::Bool, |n| format!("(!{}.is_some)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "unwrap" => {
                        let oc = self.consume(ov);
                        let t = self.fresh();
                        Ok(self.fresh_val(
                            format!(
                                "({{ {} {} = {}; if (!{}.is_some) lg_panic(\"unwrap sobre None\"); {}.value; }})",
                                ct, t, oc, t, t
                            ),
                            inner_ty,
                        ))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de Option no soportado: `{}`", name)),
                }
            }
            Ty::Result(t0, _) => {
                let ct = self.cty(&ot);
                let ok_ty = (**t0).clone();
                match name {
                    "is_ok" => {
                        let c = self.borrow_all(vec![ov], &Ty::Bool, |n| format!("{}.ok", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "is_err" => {
                        let c = self.borrow_all(vec![ov], &Ty::Bool, |n| format!("(!{}.ok)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "unwrap" => {
                        let oc = self.consume(ov);
                        let t = self.fresh();
                        Ok(self.fresh_val(
                            format!(
                                "({{ {} {} = {}; if (!{}.ok) lg_panic(\"unwrap sobre Err\"); {}.as.ok_v; }})",
                                ct, t, oc, t, t
                            ),
                            ok_ty,
                        ))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de Result no soportado: `{}`", name)),
                }
            }
            _ => unreachable!(),
        }
    }
}
