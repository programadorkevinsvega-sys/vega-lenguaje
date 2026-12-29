use super::*;

impl Gen {
    /// Emite `lg_drop_T` y `lg_clone_T` para un tipo con memoria propia.
    /// Emite liberación para todo tipo propietario y clonación solo si es segura.
    pub(super) fn emit_glue(&mut self, ty: &Ty) {
        if !self.droppable(ty) {
            return;
        }
        let ct = format!("lg_{}", mangle(ty));
        let dn = format!("lg_drop_{}", mangle(ty));
        let cn = format!("lg_clone_{}", mangle(ty));
        let mut d = String::new();
        let mut c = String::new();

        match ty {
            Ty::ExternHandle(n) => {
                let symbol = crate::ffi_manifest::ffi_drop_symbol(n);
                self.type_defs
                    .push_str(&format!("extern void {}(void *);\n", symbol));
                d = format!(
                    " if (v->ptr != NULL) {{ {}(v->ptr); v->ptr = NULL; }}",
                    symbol
                );
            }
            Ty::Struct(n) => {
                let fields = self.structs.get(n).cloned().unwrap_or_default();
                for (f, ft) in &fields {
                    if let Some(df) = self.drop_name(ft) {
                        d.push_str(&format!(" {}(&v->f_{});", df, f));
                    }
                    if let Some(cf) = self.clone_name(ft) {
                        c.push_str(&format!(" v.f_{} = {}(v.f_{});", f, cf, f));
                    }
                }
            }
            Ty::Enum(n) => {
                let variants = self.enums.get(n).cloned().unwrap_or_default();
                let mut dcases = String::new();
                let mut ccases = String::new();
                for (vn, tys) in &variants {
                    let mut dl = String::new();
                    let mut cl = String::new();
                    for (i, t) in tys.iter().enumerate() {
                        if let Some(df) = self.drop_name(t) {
                            dl.push_str(&format!(" {}(&v->as.{}.f{});", df, vn, i));
                        }
                        if let Some(cf) = self.clone_name(t) {
                            cl.push_str(&format!(
                                " v.as.{}.f{} = {}(v.as.{}.f{});",
                                vn, i, cf, vn, i
                            ));
                        }
                    }
                    if !dl.is_empty() {
                        dcases.push_str(&format!(
                            " case lg_{}_T_{}:{} break;",
                            mangle(&Ty::Enum(n.clone())),
                            vn,
                            dl
                        ));
                    }
                    if !cl.is_empty() {
                        ccases.push_str(&format!(
                            " case lg_{}_T_{}:{} break;",
                            mangle(&Ty::Enum(n.clone())),
                            vn,
                            cl
                        ));
                    }
                }
                d = format!(" switch (v->tag) {{{} default: break; }}", dcases);
                c = format!(" switch (v.tag) {{{} default: break; }}", ccases);
            }
            Ty::Option(t) => {
                if let Some(df) = self.drop_name(t) {
                    d = format!(" if (v->is_some) {}(&v->value);", df);
                }
                if let Some(cf) = self.clone_name(t) {
                    c = format!(" if (v.is_some) v.value = {}(v.value);", cf);
                }
            }
            Ty::Result(a, b) => {
                let okd = self
                    .drop_name(a)
                    .map(|f| format!("{}(&v->as.ok_v);", f))
                    .unwrap_or_default();
                let errd = self
                    .drop_name(b)
                    .map(|f| format!("{}(&v->as.err_v);", f))
                    .unwrap_or_default();
                let okc = self
                    .clone_name(a)
                    .map(|f| format!("v.as.ok_v = {}(v.as.ok_v);", f))
                    .unwrap_or_default();
                let errc = self
                    .clone_name(b)
                    .map(|f| format!("v.as.err_v = {}(v.as.err_v);", f))
                    .unwrap_or_default();
                d = format!(" if (v->ok) {{ {} }} else {{ {} }}", okd, errd);
                c = format!(" if (v.ok) {{ {} }} else {{ {} }}", okc, errc);
            }
            _ => return,
        }

        self.type_defs.push_str(&format!(
            "static inline void {}({} *v) {{{} }}\n",
            dn, ct, d
        ));
        if self.cloneable(ty) {
            self.type_defs.push_str(&format!(
                "static inline {} {}({} v) {{{} return v; }}\n",
                ct, cn, ct, c
            ));
        }
    }
}
