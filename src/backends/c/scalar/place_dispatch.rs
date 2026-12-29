use super::*;

impl Gen {
    pub(super) fn local_decl(&mut self, name: &str, ty: Ty, value: String) -> R<()> {
        let ct = self.cty(&ty);
        let c = format!("v_{}", name);
        self.line(&format!("{} {} = {};", ct, c, value));
        let flag = if self.droppable(&ty) {
            let d = format!("d_{}", name);
            self.line(&format!("bool {} = true;", d));
            Flag::Owned(d)
        } else {
            Flag::None
        };
        self.declare(
            name,
            Local {
                c,
                ty,
                is_ptr: false,
                flag,
            },
        );
        Ok(())
    }

    /// `lhs = nv`, liberando antes el valor anterior si tenía memoria propia.
    pub(super) fn assign_place(&mut self, lhs: &str, ty: &Ty, nv: String, flag: Option<&Flag>) {
        match self.glue_drop(ty) {
            None => self.line(&format!("{} = {};", lhs, nv)),
            Some(df) => {
                let t = self.fresh();
                let ct = self.cty(ty);
                match flag {
                    Some(Flag::Owned(d)) => self.line(&format!(
                        "{{ {} {} = {}; if ({}) {}(&{}); {} = {}; {} = true; }}",
                        ct, t, nv, d, df, lhs, lhs, t, d
                    )),
                    _ => self.line(&format!(
                        "{{ {} {} = {}; {}(&{}); {} = {}; }}",
                        ct, t, nv, df, lhs, lhs, t
                    )),
                }
            }
        }
    }

    pub(super) fn method_call(&mut self, obj: &Expr, name: &str, args: &[Arg]) -> R<Val> {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() {
                if self.std_modules.contains(o) {
                    return self.std_call(o, name, args);
                }
                if self.external_modules.contains(o) {
                    if let Some(def) = self
                        .external_fns
                        .get(&(o.clone(), name.to_string()))
                        .cloned()
                    {
                        return self.call_def(&def, None, args);
                    }
                    if let Some(decl) = self
                        .external_generic_fns
                        .get(&(o.clone(), name.to_string()))
                        .cloned()
                    {
                        return self.call_external_generic(o, &decl, args, None);
                    }
                    return self.err(format!(
                        "función externa {}.{} sin símbolo ABI verificable",
                        o, name
                    ));
                }
                if self.enum_names.contains(o) {
                    return self.enum_ctor(o, name, args);
                }
                if self.enum_templates.contains_key(o) {
                    return self.generic_enum_ctor(o, name, args, None);
                }
                if self.struct_names.contains(o) {
                    return match self.pick_method(o, name) {
                        Some(def) => self.call_def(&def, None, args),
                        None => self.err(format!("el tipo `{}` no tiene la función `{}`", o, name)),
                    };
                }
            }
        }
        let ov = self.expr(obj, None)?;
        let ot = ov.ty.clone();
        match &ot {
            Ty::Struct(_) | Ty::Enum(_) | Ty::Str | Ty::ExternHandle(_) => {
                self.method_call_nominal(ov, name, args)
            }
            Ty::Handle(_) => self.method_call_handle(ov, name, args),
            Ty::Map(_, _) | Ty::List(_) => self.method_call_collections(ov, name, args),
            Ty::Option(_) | Ty::Result(_, _) => self.method_call_results(ov, name),
            _ => self.err(format!("método `{}` sobre un tipo no soportado", name)),
        }
    }
}
