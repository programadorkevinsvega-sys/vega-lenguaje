use super::*;

impl Gen {
    pub(super) fn ensure_extern_handle(&mut self, n: &str) {
        let key = c_type_name(n);
        if !self.emitted.insert(key.clone()) {
            return;
        }
        self.type_defs.push_str(&format!(
            "typedef struct {} {{ void *ptr; }} {};\n",
            key, key
        ));
        self.emit_glue(&Ty::ExternHandle(n.to_string()));
        self.type_defs.push('\n');
    }

    pub(super) fn ensure_struct(&mut self, n: &str) {
        let key = c_type_name(n);
        if !self.emitted.insert(key.clone()) {
            return;
        }
        let fields = self.structs.get(n).cloned().unwrap_or_default();
        let mut s = format!("typedef struct {} {{\n", key);
        for (fname, fty) in &fields {
            let ct = self.cty(fty);
            s.push_str(&format!("    {} f_{};\n", ct, fname));
        }
        if fields.is_empty() {
            s.push_str("    uint8_t empty_;\n");
        }
        s.push_str(&format!("}} {};\n", key));
        self.type_defs.push_str(&s);
        self.emit_glue(&Ty::Struct(n.to_string()));
        self.type_defs.push('\n');
    }

    pub(super) fn ensure_enum(&mut self, n: &str) {
        let key = c_type_name(n);
        if !self.emitted.insert(key.clone()) {
            return;
        }
        let variants = self.enums.get(n).cloned().unwrap_or_default();
        let mut payload_c: Vec<Vec<String>> = Vec::new();
        for (_, tys) in &variants {
            let mut v = Vec::new();
            for t in tys {
                v.push(self.cty(t));
            }
            payload_c.push(v);
        }
        let tags: Vec<String> = variants
            .iter()
            .map(|(v, _)| format!("lg_{}_T_{}", n, v))
            .collect();
        let mut s = String::new();
        if !tags.is_empty() {
            s.push_str(&format!("enum {{ {} }};\n", tags.join(", ")));
        }
        s.push_str(&format!("typedef struct {} {{\n    int tag;\n", key));
        if variants.iter().any(|(_, t)| !t.is_empty()) {
            s.push_str("    union {\n");
            for ((vname, tys), cts) in variants.iter().zip(payload_c.iter()) {
                if tys.is_empty() {
                    continue;
                }
                s.push_str("        struct { ");
                for (i, ct) in cts.iter().enumerate() {
                    s.push_str(&format!("{} f{}; ", ct, i));
                }
                s.push_str(&format!("}} {};\n", vname));
            }
            s.push_str("    } as;\n");
        }
        s.push_str(&format!("}} {};\n", key));
        for ((vname, tys), cts) in variants.iter().zip(payload_c.iter()) {
            let params = if tys.is_empty() {
                "void".to_string()
            } else {
                cts.iter()
                    .enumerate()
                    .map(|(i, ct)| format!("{} f{}", ct, i))
                    .collect::<Vec<String>>()
                    .join(", ")
            };
            s.push_str(&format!(
                "static inline {} lg_{}_mk_{}({}) {{ {} r; memset(&r, 0, sizeof r); r.tag = lg_{}_T_{};",
                key, n, vname, params, key, n, vname
            ));
            for i in 0..tys.len() {
                s.push_str(&format!(" r.as.{}.f{} = f{};", vname, i, i));
            }
            s.push_str(" return r; }\n");
        }
        self.type_defs.push_str(&s);
        self.emit_glue(&Ty::Enum(n.to_string()));
        self.type_defs.push('\n');
    }
}
