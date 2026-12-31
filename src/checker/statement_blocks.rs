use super::analysis_helpers::merge;
use super::{Checker, Ctx, Env};
use crate::ast::{Expr, Stmt};

impl Checker {
    pub(super) fn if_stmt(
        &mut self,
        branches: &[(Expr, Vec<Stmt>)],
        else_body: Option<&[Stmt]>,
        env: &mut Env,
    ) -> bool {
        let mut cur = env.clone();
        let mut outs: Vec<Env> = Vec::new();
        for (cond, body) in branches {
            self.eval(cond, Ctx::Read, &mut cur);
            let mut b = cur.clone();
            if !self.block(body, &mut b) {
                outs.push(b);
            }
        }
        let mut e = cur.clone();
        let else_diverged = match else_body {
            Some(body) => self.block(body, &mut e),
            None => false,
        };
        if !else_diverged {
            outs.push(e);
        }
        if outs.is_empty() {
            return true;
        }
        let merged = merge(&cur, &outs);
        *env = merged;
        false
    }
}
