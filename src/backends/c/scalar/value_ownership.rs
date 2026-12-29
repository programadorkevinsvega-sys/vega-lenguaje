use super::*;

impl Gen {
    /// Transfiere un valor a un nuevo dueño. Los handles opacos no se
    /// pueden clonar: en ese caso el movimiento apaga siempre la bandera del
    /// dueño, y cualquier ruta que intentara duplicar el handle hace panic.
    pub(super) fn consume(&mut self, v: Val) -> String {
        if !self.droppable(&v.ty) {
            return v.c;
        }
        let clone = self.glue_clone(&v.ty);
        let ct = self.cty(&v.ty);
        let invalid_clone = format!(
            "({{ lg_panic(\"intento de duplicar un recurso no clonable\"); ({}){{0}}; }})",
            ct
        );
        match &v.k {
            K::Static | K::Temp => v.c,
            K::Alias => clone
                .map(|f| format!("{}({})", f, v.c))
                .unwrap_or(invalid_clone),
            K::Field { owner } => {
                let flag = self.lookup(owner).map(|l| l.flag.clone());
                match flag {
                    Some(Flag::Owned(d)) => {
                        let moved = self.fresh();
                        let copy = clone
                            .map(|f| format!("{}({})", f, v.c))
                            .unwrap_or(invalid_clone);
                        format!(
                            "({{ {ct} {moved}; if ({d}) {{ {moved} = {value}; {value} = ({ct}){{0}}; }} else {{ {moved} = {copy}; }} {moved}; }})",
                            ct = ct,
                            moved = moved,
                            d = d,
                            value = v.c,
                            copy = copy
                        )
                    }
                    _ => clone
                        .map(|f| format!("{}({})", f, v.c))
                        .unwrap_or(invalid_clone),
                }
            }
            K::Var(n) => {
                let flag = self.lookup(n).map(|l| l.flag.clone());
                match flag {
                    Some(Flag::Owned(d)) => {
                        if let Some(f) = clone {
                            format!("({} ? ({} = false, {}) : {}({}))", d, d, v.c, f, v.c)
                        } else {
                            format!("({} ? ({} = false, {}) : {})", d, d, v.c, invalid_clone)
                        }
                    }
                    _ => clone
                        .map(|f| format!("{}({})", f, v.c))
                        .unwrap_or(invalid_clone),
                }
            }
        }
    }

    /// Usa valores solo para leerlos: los temporales con memoria propia se
    /// guardan en variables y se liberan justo después, dentro de la expresión.
    pub(super) fn borrow_all(
        &mut self,
        vals: Vec<Val>,
        ret: &Ty,
        f: impl FnOnce(&[String]) -> String,
    ) -> String {
        let mut decls = String::new();
        let mut drops = String::new();
        let mut names: Vec<String> = Vec::new();
        for v in vals {
            if v.k == K::Temp {
                if let Some(df) = self.glue_drop(&v.ty) {
                    let t = self.fresh();
                    let ct = self.cty(&v.ty);
                    decls.push_str(&format!("{} {} = {}; ", ct, t, v.c));
                    drops.push_str(&format!("{}(&{}); ", df, t));
                    names.push(t);
                    continue;
                }
            }
            names.push(v.c);
        }
        let body = f(&names);
        if decls.is_empty() {
            return body;
        }
        let r = self.fresh();
        let rc = self.cty(ret);
        format!("({{ {}{} {} = {}; {}{}; }})", decls, rc, r, body, drops, r)
    }
}
