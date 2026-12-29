use super::*;

impl Gen {
    pub(super) fn builtin_print(&mut self, args: &[Arg]) -> R<Val> {
        if args.len() != 1 {
            return self.err("`print` recibe un argumento");
        }
        let v = self.expr(&args[0].value, None)?;
        let f = match &v.ty {
            Ty::Str => "lg_print_str",
            Ty::Int => "lg_print_int",
            Ty::Float => "lg_print_float",
            Ty::Bool => "lg_print_bool",
            _ => {
                return self.err("`print` solo soporta Int, Float, Bool y String; usa `to_string`")
            }
        };
        let c = self.borrow_all(vec![v], &Ty::Unit, |n| format!("{}({})", f, n[0]));
        Ok(self.stat(c, Ty::Unit))
    }

    pub(super) fn builtin_to_string(&mut self, args: &[Arg]) -> R<Val> {
        if args.len() != 1 {
            return self.err("`to_string` recibe un argumento");
        }
        let v = self.expr(&args[0].value, None)?;
        match &v.ty {
            Ty::Str => self.clone_value(v),
            Ty::Int => Ok(self.fresh_val(format!("lg_int_to_str({})", v.c), Ty::Str)),
            Ty::Float => Ok(self.fresh_val(format!("lg_float_to_str({})", v.c), Ty::Str)),
            Ty::Bool => Ok(self.fresh_val(format!("lg_bool_to_str({})", v.c), Ty::Str)),
            _ => self.err("`to_string` solo soporta Int, Float, Bool y String"),
        }
    }

    pub(super) fn convert_from(&self, src: &Ty, dst: &Ty, val: &str) -> R<String> {
        let tn = match dst {
            Ty::Struct(n) | Ty::Enum(n) => n.clone(),
            _ => return self.err("conversión de error no soportada para este tipo"),
        };
        let found = self
            .methods
            .get(&(tn.clone(), "from".to_string()))
            .and_then(|v| {
                v.iter()
                    .find(|d| d.params.first().map(|p| &p.2) == Some(src))
            });
        match found {
            Some(d) => Ok(format!("{}({})", d.c_name, val)),
            None => self.err(format!(
                "falta `impl From[...] for {}` para convertir el error",
                tn
            )),
        }
    }

    pub(super) fn try_expr(&mut self, inner: &Expr) -> R<Val> {
        let iv = self.expr(inner, None)?;
        let it = iv.ty.clone();
        let ic = self.consume(iv);
        let tmp = self.fresh();
        let rv = self.fresh();
        let ret = self.cur_ret.clone();
        let ret_c = self.cty(&ret);
        let it_c = self.cty(&it);
        let drops = self.drops_from(0).join(" ");
        match (&it, &ret) {
            (Ty::Result(t, e), Ty::Result(_, re)) => {
                let err_val = format!("{}.as.err_v", tmp);
                let conv = if e == re {
                    err_val
                } else {
                    self.convert_from(e, re, &err_val)?
                };
                let c = format!(
                    "({{ {it_c} {tmp} = {ic}; if (!{tmp}.ok) {{ {ret_c} {rv} = (({ret_c}){{ .ok = false, .as = {{ .err_v = {conv} }} }}); {drops} return {rv}; }} {tmp}.as.ok_v; }})",
                );
                Ok(self.fresh_val(c, (**t).clone()))
            }
            (Ty::Option(t), Ty::Option(_)) => {
                let c = format!(
                    "({{ {it_c} {tmp} = {ic}; if (!{tmp}.is_some) {{ {ret_c} {rv} = (({ret_c}){{ .is_some = false }}); {drops} return {rv}; }} {tmp}.value; }})",
                );
                Ok(self.fresh_val(c, (**t).clone()))
            }
            _ => self.err(
                "`?` requiere que la función devuelva el mismo tipo (Result u Option) que la expresión",
            ),
        }
    }
}
