use crate::ast::Expr;
use crate::verified_ir::{self, ParamMode};

use super::type_support::param_mode_from_access;
use super::FunctionLowerer;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn fact_key(&self, expression: &Expr) -> usize {
        let lowered_key = expression as *const Expr as usize;
        self.expression_origins
            .get(&lowered_key)
            .copied()
            .unwrap_or(lowered_key)
    }

    pub(super) fn mode_for_access(
        &self,
        expression: &Expr,
    ) -> Result<ParamMode, verified_ir::Diagnostic> {
        let key = self.fact_key(expression);
        self.ownership_facts
            .expression_accesses
            .get(&key)
            .copied()
            .map(param_mode_from_access)
            .ok_or_else(|| {
                self.diagnostic(format!(
                    "la llamada no conserva el modo ownership del argumento {:?}",
                    expression
                ))
            })
    }
}
