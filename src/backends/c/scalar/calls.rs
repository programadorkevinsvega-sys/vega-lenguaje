use super::*;

impl Gen {
    pub(super) fn call(&mut self, callee: &Expr, args: &[Arg], expected: Option<&Ty>) -> R<Val> {
        match callee {
            Expr::Name(f) => {
                if self.lookup(f).is_some() {
                    return self
                        .err("llamar a una variable (función como valor) no está soportado");
                }
                if let Some(def) = self.fns.get(f).cloned() {
                    return self.call_def(&def, None, args);
                }
                if let Some(decl) = self.generic_fns.get(f).cloned() {
                    return self.call_generic(&decl, args, expected);
                }
                match f.as_str() {
                    "print" => return self.builtin_print(args),
                    "to_string" => return self.builtin_to_string(args),
                    "error" => {
                        if args.len() != 1 {
                            return self.err("`error` recibe un argumento");
                        }
                        let v = self.expr(&args[0].value, Some(&Ty::Str))?;
                        let c = self.consume(v);
                        return Ok(self.fresh_val(format!("lg_error({})", c), Ty::Error));
                    }
                    "Some" | "Ok" | "Err" => return self.builtin_variant(f, args, expected),
                    _ => {}
                }
                if self.struct_templates.contains_key(f) {
                    return self.generic_struct_ctor(f, args, expected);
                }
                if self.struct_names.contains(f) && !self.external_record_types.contains(f) {
                    return self.struct_ctor(f, args);
                }
                if let Some(en) = self.find_enum_for_variant(f, expected) {
                    if self.enum_templates.contains_key(&en) {
                        return self.generic_enum_ctor(&en, f, args, expected);
                    }
                    return self.enum_ctor(&en, f, args);
                }
                self.err(format!("función no soportada o no definida: `{}`", f))
            }
            Expr::Field { obj, name } => self.method_call(obj, name, args),
            _ => self.err("llamada a una expresión arbitraria: aún no soportada"),
        }
    }

    /// Prepara un argumento según el modo del parámetro.
    pub(super) fn pass_arg(
        &mut self,
        v: Val,
        mode: Mode,
        is_external: bool,
        decls: &mut String,
        drops: &mut String,
    ) -> String {
        match mode {
            Mode::Mut => format!("&{}", v.c),
            Mode::Own => self.consume(v),
            Mode::Read => {
                // No exponer lg_str (incluye heap) a C cuando el contrato es
                // read. Se materializa una sola vez y solo se pasa ptr + len.
                if is_external && v.ty == Ty::Str {
                    let t = self.fresh();
                    decls.push_str(&format!("lg_str {} = {}; ", t, v.c));
                    if v.k == K::Temp {
                        drops.push_str(&format!("lg_drop_str(&{}); ", t));
                    }
                    return format!("((lg_str_view){{ .ptr = {}.ptr, .len = {}.len }})", t, t);
                }
                if v.k == K::Temp {
                    if let Some(df) = self.glue_drop(&v.ty) {
                        let t = self.fresh();
                        let ct = self.cty(&v.ty);
                        decls.push_str(&format!("{} {} = {}; ", ct, t, v.c));
                        drops.push_str(&format!("{}(&{}); ", df, t));
                        return t;
                    }
                }
                v.c
            }
        }
    }

    pub(super) fn call_def(&mut self, def: &FnDef, recv: Option<Val>, args: &[Arg]) -> R<Val> {
        let skip = if recv.is_some() { 1 } else { 0 };
        let params: Vec<(String, Mode, Ty)> = def.params[skip..].to_vec();
        if params.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                def.c_name,
                params.len(),
                args.len()
            ));
        }
        let mut vals = Vec::new();
        for ((_, _, ty), a) in params.iter().zip(args.iter()) {
            vals.push(self.expr(&a.value, Some(ty))?);
        }
        self.call_def_vals(def, recv, vals)
    }

    /// Llamada con los argumentos ya evaluados.
    pub(super) fn call_def_vals(
        &mut self,
        def: &FnDef,
        recv: Option<Val>,
        vals: Vec<Val>,
    ) -> R<Val> {
        let skip = if recv.is_some() { 1 } else { 0 };
        let params: Vec<(String, Mode, Ty)> = def.params[skip..].to_vec();
        if params.len() != vals.len() {
            return self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                def.c_name,
                params.len(),
                vals.len()
            ));
        }
        let mut decls = String::new();
        let mut drops = String::new();
        let mut cargs: Vec<String> = Vec::new();
        if let Some(r) = recv {
            let mode = def.params[0].1;
            let c = self.pass_arg(r, mode, def.is_external, &mut decls, &mut drops);
            cargs.push(c);
        }
        for ((_, mode, _), v) in params.iter().zip(vals) {
            let c = self.pass_arg(v, *mode, def.is_external, &mut decls, &mut drops);
            cargs.push(c);
        }
        let call = format!("{}({})", def.c_name, cargs.join(", "));
        let ret = def.ret.clone();
        let c = if decls.is_empty() {
            call
        } else {
            let r = self.fresh();
            let rc = self.cty(&ret);
            format!("({{ {}{} {} = {}; {}{}; }})", decls, rc, r, call, drops, r)
        };
        Ok(self.fresh_val(c, ret))
    }
}
