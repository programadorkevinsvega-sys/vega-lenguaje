pub(in crate::verified_ir) fn verify_frontend_expressions(
    function: &FrontendFunction,
    temporary_ids: &BTreeSet<ValueId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (index, expression) in function.expressions.iter().enumerate() {
        if expression.id.0 as usize != index {
            diagnostics.push(frontend_error(function, "ValueId frontend fuera de orden"));
        }
        let requires_temporary = expression.ty.is_resource()
            && !matches!(
                &expression.kind,
                FrontendExpressionKind::Local(_)
                    | FrontendExpressionKind::Field { .. }
                    | FrontendExpressionKind::Index { .. }
            );
        let has_temporary = temporary_ids.contains(&expression.id);
        if requires_temporary != has_temporary {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "ValueId {} no conserva su slot temporal propietario",
                    expression.id.0
                ),
            ));
        }
        if frontend_type_has_unknown(&expression.ty) && expression.access != FrontendAccess::Read {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "la expresión {} tiene tipo desconocido y no puede moverse ni prestarse mut",
                    index
                ),
            ));
        }
        verify_frontend_expression(function, index, expression, diagnostics);
    }
}

#[path = "frontend_expression_match_verifier.rs"]
mod frontend_expression_match_verifier;

use super::super::frontend_type_has_unknown;
use super::super::{Diagnostic, FrontendExpressionKind, FrontendFunction};
use super::super::{FrontendAccess, ValueId};
use super::frontend_error;
use std::collections::BTreeSet;

pub(super) use frontend_expression_match_verifier::verify_frontend_expression;
