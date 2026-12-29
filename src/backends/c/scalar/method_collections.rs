use super::*;

impl Gen {
    pub(super) fn method_call_collections(&mut self, ov: Val, name: &str, args: &[Arg]) -> R<Val> {
        let ot = ov.ty.clone();
        match &ot {
            Ty::Map(kt, vt) => {
                let kt = (**kt).clone();
                let vt = (**vt).clone();
                let mc = self.cty(&ot);
                match name {
                    "len" => {
                        let c = self.borrow_all(vec![ov], &Ty::Int, |n| format!("{}.len", n[0]));
                        Ok(self.stat(c, Ty::Int))
                    }
                    "is_empty" => {
                        let c = self
                            .borrow_all(vec![ov], &Ty::Bool, |n| format!("({}.len == 0)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "contains_key" => {
                        if args.len() != 1 {
                            return self.err("`contains_key` recibe una clave");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let c = self.borrow_all(vec![ov, kv], &Ty::Bool, |n| {
                            format!("{}_contains_key({}, {})", mc, n[0], n[1])
                        });
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "get" => {
                        if args.len() != 1 {
                            return self.err("`get` recibe una clave");
                        }
                        if !self.cloneable(&vt) {
                            return self.err("Map.get requiere que el valor almacenado sea clonable; usa remove para transferirlo");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let oty = Ty::Option(Box::new(vt));
                        self.cty(&oty);
                        let c = self.borrow_all(vec![ov, kv], &oty, |n| {
                            format!("{}_get({}, {})", mc, n[0], n[1])
                        });
                        Ok(self.fresh_val(c, oty))
                    }
                    "insert" => {
                        if args.len() != 2 {
                            return self.err("`insert` recibe una clave y un valor");
                        }
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `insert` sobre un mapa temporal");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let vv = self.expr(&args[1].value, Some(&vt))?;
                        let kc = self.consume(kv);
                        let vc = self.consume(vv);
                        Ok(self.stat(format!("{}_set(&{}, {}, {})", mc, ov.c, kc, vc), Ty::Unit))
                    }
                    "remove" => {
                        if args.len() != 1 {
                            return self.err("`remove` recibe una clave");
                        }
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `remove` sobre un mapa temporal");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let oty = Ty::Option(Box::new(vt));
                        self.cty(&oty);
                        let place = ov.c.clone();
                        let c = self.borrow_all(vec![kv], &oty, |n| {
                            format!("{}_remove(&{}, {})", mc, place, n[0])
                        });
                        Ok(self.fresh_val(c, oty))
                    }
                    "keys" => {
                        let lty = Ty::List(Box::new(kt));
                        self.cty(&lty);
                        let c =
                            self.borrow_all(vec![ov], &lty, |n| format!("{}_keys({})", mc, n[0]));
                        Ok(self.fresh_val(c, lty))
                    }
                    "values" => {
                        if !self.cloneable(&vt) {
                            return self
                                .err("Map.values requiere que el valor almacenado sea clonable");
                        }
                        let lty = Ty::List(Box::new(vt));
                        self.cty(&lty);
                        let c =
                            self.borrow_all(vec![ov], &lty, |n| format!("{}_values({})", mc, n[0]));
                        Ok(self.fresh_val(c, lty))
                    }
                    "clear" => {
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `clear` sobre un mapa temporal");
                        }
                        Ok(self.stat(format!("{}_clear(&{})", mc, ov.c), Ty::Unit))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de Map no soportado: `{}`", name)),
                }
            }
            Ty::List(et) => {
                let et = (**et).clone();
                let lc = self.cty(&ot);
                match name {
                    "len" => {
                        let c = self.borrow_all(vec![ov], &Ty::Int, |n| format!("{}.len", n[0]));
                        Ok(self.stat(c, Ty::Int))
                    }
                    "is_empty" => {
                        let c = self
                            .borrow_all(vec![ov], &Ty::Bool, |n| format!("({}.len == 0)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "push" => {
                        if args.len() != 1 {
                            return self.err("`push` recibe un argumento");
                        }
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `push` sobre una lista temporal");
                        }
                        let v = self.expr(&args[0].value, Some(&et))?;
                        let c = self.consume(v);
                        Ok(self.stat(format!("{}_push(&{}, {})", lc, ov.c, c), Ty::Unit))
                    }
                    "pop" => {
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `pop` sobre una lista temporal");
                        }
                        let oty = Ty::Option(Box::new(et));
                        self.cty(&oty);
                        Ok(self.fresh_val(format!("{}_pop(&{})", lc, ov.c), oty))
                    }
                    "clear" => {
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `clear` sobre una lista temporal");
                        }
                        Ok(self.stat(format!("{}_clear(&{})", lc, ov.c), Ty::Unit))
                    }
                    "get" => {
                        if args.len() != 1 {
                            return self.err("`get` recibe un índice");
                        }
                        if !self.cloneable(&et) {
                            return self.err("List.get requiere elementos clonables; usa pop para transferir el elemento final");
                        }
                        let iv = self.expr(&args[0].value, Some(&Ty::Int))?;
                        let oty = Ty::Option(Box::new(et));
                        self.cty(&oty);
                        let c = self.borrow_all(vec![ov, iv], &oty, |n| {
                            format!("{}_get({}, {})", lc, n[0], n[1])
                        });
                        Ok(self.fresh_val(c, oty))
                    }
                    "contains" => {
                        if args.len() != 1 {
                            return self.err("`contains` recibe un valor");
                        }
                        if !matches!(et, Ty::Int | Ty::Float | Ty::Bool | Ty::Str) {
                            return self.err(
                                "`contains` solo soporta listas de Int, Float, Bool o String por ahora",
                            );
                        }
                        let v = self.expr(&args[0].value, Some(&et))?;
                        let c = self.borrow_all(vec![ov, v], &Ty::Bool, |n| {
                            format!("{}_contains({}, {})", lc, n[0], n[1])
                        });
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de List no soportado: `{}`", name)),
                }
            }
            _ => unreachable!(),
        }
    }
}
