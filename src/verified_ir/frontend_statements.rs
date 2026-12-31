use super::frontend_type_has_unknown;
use super::frontend_verifier::{frontend_error, frontend_expr, frontend_matches};
use super::{
    Diagnostic, FrontendAccess, FrontendFunction, FrontendStatement, FrontendStatementKind, Type,
};

pub(super) fn verify_frontend_statements(
    function: &FrontendFunction,
    statements: &[FrontendStatement],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for statement in statements {
        match &statement.kind {
            FrontendStatementKind::Declare { local, value } => {
                if let (Some(local), Some(value)) = (
                    function.locals.get(local.0 as usize),
                    frontend_expr(function, *value),
                ) {
                    if !frontend_matches(&local.ty, &value.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            format!("tipo de inicialización incompatible para '{}'", local.name),
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(
                        function,
                        "declaración con referencia inexistente",
                    ));
                }
            }
            FrontendStatementKind::AssignLocal { local, value } => {
                if let (Some(local), Some(value)) = (
                    function.locals.get(local.0 as usize),
                    frontend_expr(function, *value),
                ) {
                    if !local.mutable {
                        diagnostics.push(frontend_error(
                            function,
                            format!("asignación a '{}' inmutable", local.name),
                        ));
                    }
                    if frontend_type_has_unknown(&local.ty) || frontend_type_has_unknown(&value.ty)
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "asignación a '{}' con tipo sin contrato concreto",
                                local.name
                            ),
                        ));
                    }
                    if !frontend_matches(&local.ty, &value.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            format!("asignación con tipo incompatible para '{}'", local.name),
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(
                        function,
                        "asignación con referencia inexistente",
                    ));
                }
            }
            FrontendStatementKind::AssignPlace { target, value } => {
                if let (Some(target), Some(value)) = (
                    frontend_expr(function, *target),
                    frontend_expr(function, *value),
                ) {
                    if target.access != FrontendAccess::Mut {
                        diagnostics.push(frontend_error(
                            function,
                            "asignación de campo/índice sin acceso mut",
                        ));
                    }
                    if !frontend_matches(&target.ty, &value.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            "asignación de campo/índice con tipos incompatibles",
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(
                        function,
                        "asignación de campo/índice con referencia inexistente",
                    ));
                }
            }
            FrontendStatementKind::Return(value) => match value {
                Some(value)
                    if frontend_expr(function, *value)
                        .is_some_and(|expr| frontend_matches(&expr.ty, &function.return_type)) => {}
                Some(_) => {
                    diagnostics.push(frontend_error(function, "retorno con tipo incompatible"))
                }
                None if function.return_type != Type::Unit => {
                    diagnostics.push(frontend_error(function, "falta valor de retorno"))
                }
                None => {}
            },
            FrontendStatementKind::If {
                branches,
                else_body,
            } => {
                for (condition, body) in branches {
                    if frontend_expr(function, *condition).is_none_or(|expr| expr.ty != Type::Bool)
                    {
                        diagnostics.push(frontend_error(function, "condición if no es Bool"));
                    }
                    verify_frontend_statements(function, body, diagnostics);
                }
                if let Some(body) = else_body {
                    verify_frontend_statements(function, body, diagnostics);
                }
            }
            FrontendStatementKind::While { condition, body } => {
                if frontend_expr(function, *condition).is_none_or(|expr| expr.ty != Type::Bool) {
                    diagnostics.push(frontend_error(function, "condición while no es Bool"));
                }
                verify_frontend_statements(function, body, diagnostics);
            }
            FrontendStatementKind::For { iterable, body, .. } => {
                if frontend_expr(function, *iterable).is_none() {
                    diagnostics.push(frontend_error(function, "iterable no existe"));
                }
                verify_frontend_statements(function, body, diagnostics);
            }
            FrontendStatementKind::Match { scrutinee, arms } => {
                if frontend_expr(function, *scrutinee).is_none() {
                    diagnostics.push(frontend_error(function, "scrutinee no existe"));
                }
                for (_, body) in arms {
                    verify_frontend_statements(function, body, diagnostics);
                }
            }
            FrontendStatementKind::Break | FrontendStatementKind::Continue => {}
            FrontendStatementKind::Evaluate(value) => {
                if frontend_expr(function, *value).is_none() {
                    diagnostics.push(frontend_error(function, "expresión evaluada no existe"));
                }
            }
        }
    }
}
