use super::*;

impl Gen {
    pub(super) fn declare(&mut self, name: &str, l: Local) {
        if let Some(s) = self.scopes.last_mut() {
            s.locals.push((name.to_string(), l));
        }
    }

    pub(super) fn lookup(&self, name: &str) -> Option<&Local> {
        for s in self.scopes.iter().rev() {
            for (n, l) in s.locals.iter().rev() {
                if n == name {
                    return Some(l);
                }
            }
        }
        None
    }

    pub(super) fn drop_line(&self, l: &Local) -> Option<String> {
        if let Flag::Owned(d) = &l.flag {
            let f = self.drop_name(&l.ty)?;
            Some(format!("if ({}) {}(&{});", d, f, l.c))
        } else {
            None
        }
    }

    pub(super) fn drops_of_scope(&self, idx: usize) -> Vec<String> {
        match self.scopes.get(idx) {
            Some(s) => s
                .locals
                .iter()
                .rev()
                .filter_map(|(_, l)| self.drop_line(l))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Liberaciones de todos los ámbitos desde `idx` hasta el más interno.
    pub(super) fn drops_from(&self, idx: usize) -> Vec<String> {
        let mut out = Vec::new();
        for i in (idx..self.scopes.len()).rev() {
            out.extend(self.drops_of_scope(i));
        }
        out
    }

    pub(super) fn emit_return(&mut self, c: Option<String>) {
        let value = c.unwrap_or_else(|| "0".to_string());
        let drops = self.drops_from(0);
        if drops.is_empty() {
            self.line(&format!("return {};", value));
            return;
        }
        let ret = self.cur_ret.clone();
        let rc = self.cty(&ret);
        self.line("{");
        self.indent += 1;
        self.line(&format!("{} r_ = {};", rc, value));
        for d in drops {
            self.line(&d);
        }
        self.line("return r_;");
        self.indent -= 1;
        self.line("}");
    }
}
