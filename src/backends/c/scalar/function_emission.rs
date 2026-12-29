use super::*;

impl Gen {
    pub(super) fn gen_fn(&mut self, f: &FnDecl, def: &FnDef) -> R<()> {
        let body = match &f.body {
            Some(b) => b,
            None => return Ok(()),
        };
        self.cur_ret = def.ret.clone();
        self.scopes = vec![Scope::default()];
        self.loop_stack.clear();
        self.tmp = 0;
        self.out.clear();
        self.indent = 1;

        let mut params_c = Vec::new();
        for (name, mode, ty) in &def.params {
            let ct = self.cty(ty);
            let c = format!("v_{}", name);
            let is_ptr = *mode == Mode::Mut;
            if is_ptr {
                params_c.push(format!("{}* {}", ct, c));
            } else {
                params_c.push(format!("{} {}", ct, c));
            }
            let flag = if !self.droppable(ty) {
                Flag::None
            } else if *mode == Mode::Own {
                let d = format!("d_{}", name);
                self.line(&format!("bool {} = true;", d));
                Flag::Owned(d)
            } else {
                Flag::Borrowed
            };
            self.declare(
                name,
                Local {
                    c,
                    ty: ty.clone(),
                    is_ptr,
                    flag,
                },
            );
        }
        let ret_c = self.cty(&def.ret);
        let sig = format!(
            "static {} {}({})",
            ret_c,
            def.c_name,
            if params_c.is_empty() {
                "void".to_string()
            } else {
                params_c.join(", ")
            }
        );
        self.protos.push_str(&format!("{};\n", sig));

        self.block_stmts(body, true)?;
        if def.ret == Ty::Unit {
            for d in self.drops_of_scope(0) {
                self.line(&d);
            }
            self.line("return 0;");
        } else {
            self.line("__builtin_unreachable();");
        }
        let text = format!("{} {{\n{}}}\n\n", sig, self.out);
        self.bodies.push_str(&text);
        Ok(())
    }
}
