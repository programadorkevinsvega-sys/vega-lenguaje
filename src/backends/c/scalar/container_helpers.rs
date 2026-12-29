use super::*;

impl Gen {
    /// Funciones de apoyo de una instancia de Map (hash, igualdad, drop y clone de
    /// clave y valor) seguidas de la plantilla genérica de `map_template.h`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_map_helpers(
        &mut self,
        ty: &Ty,
        n: &str,
        kc: &str,
        vc: &str,
        oc: &str,
        lk: &str,
        lv: &str,
    ) {
        let (k, v) = match ty {
            Ty::Map(k, v) => ((**k).clone(), (**v).clone()),
            _ => return,
        };
        let hash = match &k {
            Ty::Int => "return lg_hash_int(k);",
            _ => "return lg_hash_str(k);",
        };
        let eq = match &k {
            Ty::Int => "return a == b;",
            _ => "return lg_str_eq(a, b);",
        };
        let dropk = self
            .drop_name(&k)
            .map(|f| format!("{}(k);", f))
            .unwrap_or_else(|| "(void)k;".to_string());
        let clonek = self
            .clone_name(&k)
            .map(|f| format!("return {}(k);", f))
            .unwrap_or_else(|| "return k;".to_string());
        let dropv = self
            .drop_name(&v)
            .map(|f| format!("{}(v);", f))
            .unwrap_or_else(|| "(void)v;".to_string());
        let clonev = self
            .clone_name(&v)
            .map(|f| format!("return {}(v);", f))
            .unwrap_or_else(|| {
                if self.cloneable(&v) {
                    "return v;".to_string()
                } else {
                    format!(
                        "(void)v; lg_panic(\"intento de clonar un valor FFI no clonable\"); return ({}){{0}};",
                        vc
                    )
                }
            });
        let mut s = String::new();
        s.push_str(&format!(
            "static inline {kc} {n}_key_view({kc} k) {{ return k; }}\n"
        ));
        s.push_str(&format!(
            "static inline uint64_t {n}_hash({kc} k) {{ {hash} }}\n"
        ));
        s.push_str(&format!(
            "static inline bool {n}_eq({kc} a, {kc} b) {{ {eq} }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_dropk({kc} *k) {{ {dropk} }}\n"
        ));
        s.push_str(&format!(
            "static inline {kc} {n}_clonek({kc} k) {{ {clonek} }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_dropv({vc} *v) {{ {dropv} }}\n"
        ));
        s.push_str(&format!(
            "static inline {vc} {n}_clonev({vc} v) {{ {clonev} }}\n"
        ));
        let values_impl = format!(
            "static inline {lv} {n}_values({n} m) {{\n\
             {n}_validate(&m);\n\
             {lv} r = {{ 0 }};\n\
             for (int64_t i = 0; i < m.n; i++) {{\n\
                 if (m.ents[i].live) {lv}_push(&r, {n}_clonev(m.ents[i].val));\n\
             }}\n\
             return r;\n\
             }}\n"
        );
        let body = MAP_TEMPLATE
            .replace("@N@", n)
            .replace("@M@", &mangle(ty))
            .replace("@K@", kc)
            .replace("@KV@", kc)
            .replace("@V@", vc)
            .replace("@OPT@", oc)
            .replace("@OPT_ACTIVE_INIT@", "")
            .replace("@LK@", lk)
            .replace("@LV@", lv)
            .replace("@VALUES_IMPL@", &values_impl);
        s.push_str(&body);
        s.push('\n');
        self.type_defs.push_str(&s);
    }

    /// Funciones C de una `List[T]`: new, push, at, pop, get, clear, contains,
    /// drop y clone.
    pub(super) fn emit_list_helpers(&mut self, ty: &Ty) {
        let et_ty = match ty {
            Ty::List(t) => (**t).clone(),
            _ => return,
        };
        let n = format!("lg_{}", mangle(ty));
        let m = mangle(ty);
        let et = self.cty(&et_ty);
        let opt = Ty::Option(Box::new(et_ty.clone()));
        let on = self.cty(&opt);
        let clear_drop = self
            .drop_name(&et_ty)
            .map(|f| format!("{}(&l->ptr[i]);", f))
            .unwrap_or_default();
        let clone_elem = self
            .clone_name(&et_ty)
            .map(|f| format!("{}(v.ptr[i])", f))
            .unwrap_or_else(|| {
                if self.cloneable(&et_ty) {
                    "v.ptr[i]".to_string()
                } else {
                    format!(
                        "({{ lg_panic(\"intento de clonar un elemento FFI no clonable\"); ({}){{0}}; }})",
                        et
                    )
                }
            });
        let get_elem = self
            .clone_name(&et_ty)
            .map(|f| format!("{}(l.ptr[i])", f))
            .unwrap_or_else(|| {
                if self.cloneable(&et_ty) {
                    "l.ptr[i]".to_string()
                } else {
                    format!(
                        "({{ lg_panic(\"intento de copiar un elemento FFI no clonable\"); ({}){{0}}; }})",
                        et
                    )
                }
            });
        let eq = match &et_ty {
            Ty::Int | Ty::Float | Ty::Bool => Some("l.ptr[i] == x".to_string()),
            Ty::Str => Some("lg_str_eq(l.ptr[i], x)".to_string()),
            _ => None,
        };
        let mut s = String::new();
        s.push_str(&format!(
            "static inline {n} {n}_new(void) {{ {n} l = {{ 0, 0, 0, 0 }}; return l; }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_push({n} *l, {et} v) {{ if (l->len == l->cap) {{ int64_t cap = l->cap ? l->cap * 2 : 4; l->ptr = ({et} *)lg_runtime_realloc(l->ptr, (size_t)cap * sizeof({et})); l->ids = (uint64_t *)lg_runtime_realloc(l->ids, (size_t)cap * sizeof(uint64_t)); l->cap = cap; }} l->ptr[l->len] = v; l->ids[l->len] = lg_dynamic_id_next(); l->len++; }}\n"
        ));
        s.push_str(&format!(
            "static inline {et} *{n}_at({n} l, int64_t i) {{ if (i < 0 || i >= l.len) lg_panic(\"indice fuera de rango\"); return &l.ptr[i]; }}\n"
        ));
        s.push_str(&format!(
            "static inline {on} {n}_pop({n} *l) {{ {on} r; memset(&r, 0, sizeof r); if (l->len > 0) {{ l->len--; r.is_some = true; r.value = l->ptr[l->len]; lg_runtime_retire_id(&l->ids[l->len]); }} return r; }}\n"
        ));
        s.push_str(&format!(
            "static inline {on} {n}_get({n} l, int64_t i) {{ {on} r; memset(&r, 0, sizeof r); if (i >= 0 && i < l.len) {{ r.is_some = true; r.value = {get_elem}; }} return r; }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_clear({n} *l) {{ for (int64_t i = l->len; i-- > 0;) {{ lg_runtime_retire_id(&l->ids[i]); {clear_drop} }} l->len = 0; }}\n"
        ));
        if let Some(eq) = eq {
            s.push_str(&format!(
                "static inline bool {n}_contains({n} l, {et} x) {{ for (int64_t i = 0; i < l.len; i++) {{ if ({eq}) return true; }} return false; }}\n"
            ));
        }
        s.push_str(&format!(
            "static inline void lg_drop_{m}({n} *v) {{ {n}_clear(v); lg_runtime_release_list_storage(v->ptr, v->ids); v->ptr = 0; v->ids = 0; v->len = 0; v->cap = 0; }}\n"
        ));
        s.push_str(&format!(
            "static inline {n} lg_clone_{m}({n} v) {{ {n} r = {{ 0, 0, 0, 0 }}; for (int64_t i = 0; i < v.len; i++) {{ {n}_push(&r, {clone_elem}); }} return r; }}\n\n"
        ));
        self.type_defs.push_str(&s);
    }
}
