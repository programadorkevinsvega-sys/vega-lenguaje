use super::*;

impl Gen {
    #[cfg(test)]
    pub(super) fn finish(&mut self) -> String {
        let main_def = self.fns.get("main").cloned();
        let mut main_c = String::new();
        if let Some(d) = main_def {
            match &d.ret {
                Ty::Result(_, _) => {
                    let rc = self.cty(&d.ret);
                    main_c.push_str(&format!(
                        "int main(void) {{\n    {} r = {}();\n    if (!r.ok) {{\n        fputs(\"error: \", stderr);\n        if (r.as.err_v.msg.len) fwrite(r.as.err_v.msg.ptr, 1, (size_t)r.as.err_v.msg.len, stderr);\n        fputc('\\n', stderr);\n        lg_drop_Error(&r.as.err_v);\n        return 1;\n    }}\n    return 0;\n}}\n",
                        rc, d.c_name
                    ));
                }
                _ => {
                    main_c.push_str(&format!(
                        "int main(void) {{\n    {}();\n    return 0;\n}}\n",
                        d.c_name
                    ));
                }
            }
        }
        let mut out = String::new();
        out.push_str("/* Generado por `lenguaje`. No editar a mano. */\n");
        out.push_str(RUNTIME);
        out.push('\n');
        out.push_str(&self.type_defs);
        out.push_str(&self.protos);
        out.push('\n');
        out.push_str(&self.bodies);
        out.push_str(&main_c);
        out
    }

    // ---------- utilidades de emisión ----------

    pub(super) fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    pub(super) fn fresh(&mut self) -> String {
        self.tmp += 1;
        format!("t_{}", self.tmp)
    }

    pub(super) fn stat(&self, c: String, ty: Ty) -> Val {
        Val {
            c,
            ty,
            k: K::Static,
        }
    }

    /// Valor recién producido: Temp si el tipo tiene memoria propia.
    pub(super) fn fresh_val(&self, c: String, ty: Ty) -> Val {
        let k = if self.droppable(&ty) {
            K::Temp
        } else {
            K::Static
        };
        Val { c, ty, k }
    }
}
