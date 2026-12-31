use super::analysis_helpers::merge;
use super::{Checker, Ctx, Env, Var};
use crate::ast::{Expr, Stmt};

impl Checker {
    /// Analiza el bucle hasta alcanzar un punto fijo del estado de entrada.
    /// La salida une la ruta de cero iteraciones con todas las rutas de vuelta.
    pub(super) fn run_loop(
        &mut self,
        env: &mut Env,
        cond: Option<&Expr>,
        binds: &[(String, Var)],
        frozen: Option<String>,
        body: &[Stmt],
    ) {
        if let Some(f) = &frozen {
            self.frozen.push(f.clone());
        }
        let entry = env.clone();
        let mut head = entry.clone();

        loop {
            let mut backedge = head.clone();
            if let Some(c) = cond {
                self.eval(c, Ctx::Read, &mut backedge);
            }
            for (n, v) in binds {
                backedge.vars.insert(n.clone(), v.clone());
            }
            let diverged = self.block(body, &mut backedge);

            for (n, _) in binds {
                match entry.vars.get(n) {
                    Some(v) => {
                        backedge.vars.insert(n.clone(), v.clone());
                    }
                    None => {
                        backedge.vars.remove(n);
                    }
                }
            }

            let next = if diverged {
                entry.clone()
            } else {
                merge(&entry, &[entry.clone(), backedge])
            };
            if next == head {
                break;
            }
            head = next;
        }

        *env = head;
        if frozen.is_some() {
            self.frozen.pop();
        }
    }

    // ---------- expresiones ----------
}
