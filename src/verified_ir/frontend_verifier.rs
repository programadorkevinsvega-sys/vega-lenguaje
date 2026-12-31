#[path = "frontend_expression_verifier.rs"]
mod frontend_expression_verifier;

use super::frontend_statements::verify_frontend_statements;
pub(super) use frontend_expression_verifier::verify_frontend_expressions;
pub(super) use frontend_module_verifier::verify_frontend_module;
pub(super) use frontend_verifier_helpers::{frontend_error, frontend_expr, frontend_matches};
#[path = "frontend_module_verifier.rs"]
mod frontend_module_verifier;
#[path = "frontend_verifier_helpers.rs"]
mod frontend_verifier_helpers;

use super::frontend_and_flow_models::Diagnostic;
use super::frontend_and_flow_models::{
    FrontendExpressionKind, FrontendFunction, FrontendStatement, FrontendStatementKind,
};
use super::types_ids::{ParamMode, Type, ValueId, ValueOwnership};
use std::collections::BTreeSet;

pub(crate) fn frontend_type_has_unknown(ty: &Type) -> bool {
    match ty {
        Type::Unknown(_) | Type::AnyRead => true,
        Type::Vega {
            ownership, args, ..
        } => *ownership == ValueOwnership::Unknown || args.iter().any(frontend_type_has_unknown),
        Type::Function { params, result } => {
            params.iter().any(frontend_type_has_unknown) || frontend_type_has_unknown(result)
        }
        Type::Ref { pointee, .. } => frontend_type_has_unknown(pointee),
        _ => false,
    }
}

pub(super) fn check_frontend_child(
    function: &FrontendFunction,
    parent_index: usize,
    child: ValueId,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if child.0 as usize >= parent_index {
        diagnostics.push(frontend_error(
            function,
            format!("ValueId {} no está definido antes de su uso", child.0),
        ));
    }
}

fn frontend_block_returns(statements: &[FrontendStatement]) -> bool {
    match statements.last().map(|statement| &statement.kind) {
        Some(FrontendStatementKind::Return(_)) => true,
        Some(FrontendStatementKind::If {
            branches,
            else_body: Some(else_body),
        }) => {
            !branches.is_empty()
                && branches
                    .iter()
                    .all(|(_, body)| frontend_block_returns(body))
                && frontend_block_returns(else_body)
        }
        Some(FrontendStatementKind::Match { arms, .. }) => {
            !arms.is_empty() && arms.iter().all(|(_, body)| frontend_block_returns(body))
        }
        _ => false,
    }
}

pub(crate) fn verify_frontend_function(
    function: &FrontendFunction,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if function.return_type != Type::Unit && !frontend_block_returns(&function.body) {
        diagnostics.push(frontend_error(
            function,
            "no todos los caminos del cuerpo frontend terminan en Return explícito o implícito",
        ));
    }
    if function.return_type != Type::Unit && frontend_type_has_unknown(&function.return_type) {
        diagnostics.push(frontend_error(
            function,
            "el tipo de retorno no está completamente resuelto",
        ));
    }
    if !function.ownership_checked {
        diagnostics.push(frontend_error(
            function,
            "falta el hecho de que ownership verificó esta función",
        ));
    }

    let mut temporary_ids = BTreeSet::new();
    let mut temporary_locals = BTreeSet::new();
    for (value, local_id) in &function.temporary_values {
        let expression = function.expressions.get(value.0 as usize);
        let local = function.locals.get(local_id.0 as usize);
        let valid_expression = expression.is_some_and(|expression| {
            expression.id == *value
                && expression.ty.is_resource()
                && !matches!(
                    &expression.kind,
                    FrontendExpressionKind::Local(_)
                        | FrontendExpressionKind::Field { .. }
                        | FrontendExpressionKind::Index { .. }
                )
        });
        let valid_local = match (expression, local) {
            (Some(expression), Some(local)) => {
                local.id == *local_id && local.ty == expression.ty && local.parameter.is_none()
            }
            _ => false,
        };
        if !temporary_ids.insert(*value)
            || !temporary_locals.insert(*local_id)
            || !valid_expression
            || !valid_local
        {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "temporal propietario inválido o duplicado para ValueId {}",
                    value.0
                ),
            ));
        }
    }

    for (index, local) in function.locals.iter().enumerate() {
        if local.id.0 as usize != index {
            diagnostics.push(frontend_error(function, "LocalId frontend fuera de orden"));
        }
        if frontend_type_has_unknown(&local.ty) && !matches!(local.parameter, Some(ParamMode::Read))
        {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "el local '{}' tiene tipo desconocido y no puede tener ownership mutable: {:?}",
                    local.name, local.ty
                ),
            ));
        }
    }

    for parameter in &function.params {
        match function.locals.get(parameter.local.0 as usize) {
            Some(local) if local.parameter == Some(parameter.mode) => {
                if parameter.mode != ParamMode::Read && frontend_type_has_unknown(&local.ty) {
                    diagnostics.push(frontend_error(
                        function,
                        format!(
                            "el parámetro {:?} '{}' tiene un tipo sin contrato concreto",
                            parameter.mode, local.name
                        ),
                    ));
                }
            }
            Some(local) => diagnostics.push(frontend_error(
                function,
                format!(
                    "el modo del parámetro '{}' no coincide con su local",
                    local.name
                ),
            )),
            None => diagnostics.push(frontend_error(
                function,
                "parámetro con LocalId inexistente",
            )),
        }
    }

    if function.return_type.is_reference() {
        let origin = function.return_origin.as_deref().unwrap_or("");
        if origin.is_empty()
            || !function.params.iter().any(|param| {
                function
                    .locals
                    .get(param.local.0 as usize)
                    .is_some_and(|local| local.name == origin)
            })
        {
            diagnostics.push(frontend_error(
                function,
                "el retorno prestado no conserva un parámetro de origen válido",
            ));
        }
    }

    verify_frontend_expressions(function, &temporary_ids, diagnostics);

    verify_frontend_statements(function, &function.body, diagnostics);
}
