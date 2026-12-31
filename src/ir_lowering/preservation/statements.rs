use crate::ast::{Expr, Stmt, StmtKind};
use crate::checker::OwnershipAccess;
use crate::verified_ir::{FrontendFunction, FrontendStatement, FrontendStatementKind, ValueId};

use super::super::FunctionLowerer;
use super::{helpers, patterns};

pub(super) fn verify_source_statements(
    lowerer: &FunctionLowerer<'_>,
    function: &FrontendFunction,
    source: &[Stmt],
    lowered: &[FrontendStatement],
    implicit_return: bool,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    if source.len() != lowered.len() {
        diagnostics.push(lowerer.source_diagnostic(format!(
            "cantidad de sentencias IR {} distinta de la fuente {}",
            lowered.len(),
            source.len()
        )));
    }
    for (index, (statement, actual)) in source.iter().zip(lowered).enumerate() {
        let tail = implicit_return && index + 1 == source.len();
        verify_statement(lowerer, function, statement, actual, tail, diagnostics);
    }
}

fn verify_statement(
    lowerer: &FunctionLowerer<'_>,
    function: &FrontendFunction,
    source: &Stmt,
    lowered: &FrontendStatement,
    implicit_return: bool,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    match (&source.kind, &lowered.kind) {
        (
            StmtKind::Let {
                name,
                mutable,
                ty,
                value,
            },
            FrontendStatementKind::Declare {
                local,
                value: lowered_value,
            },
        ) => {
            helpers::verify_binding(
                lowerer,
                function,
                helpers::Binding {
                    local: *local,
                    name,
                    mutable: *mutable,
                    annotation: ty.as_ref(),
                    value,
                },
                diagnostics,
            );
            lowerer.verify_source_expression(value, *lowered_value, function, None, diagnostics);
        }
        (
            StmtKind::Assign {
                target: Expr::Name(name),
                value,
            },
            FrontendStatementKind::AssignLocal {
                local,
                value: lowered_value,
            },
        ) => {
            helpers::verify_local_name(lowerer, function, *local, name, diagnostics);
            lowerer.verify_source_expression(value, *lowered_value, function, None, diagnostics);
        }
        (
            StmtKind::Assign {
                target: Expr::Name(name),
                value,
            },
            FrontendStatementKind::Declare {
                local,
                value: lowered_value,
            },
        ) => {
            helpers::verify_binding(
                lowerer,
                function,
                helpers::Binding {
                    local: *local,
                    name,
                    mutable: false,
                    annotation: None,
                    value,
                },
                diagnostics,
            );
            lowerer.verify_source_expression(value, *lowered_value, function, None, diagnostics);
        }
        (
            StmtKind::Assign { target, value },
            FrontendStatementKind::AssignPlace {
                target: lowered_target,
                value: lowered_value,
            },
        ) => {
            lowerer.verify_source_expression(
                target,
                *lowered_target,
                function,
                Some(OwnershipAccess::Mut),
                diagnostics,
            );
            lowerer.verify_source_expression(value, *lowered_value, function, None, diagnostics);
        }
        (StmtKind::Return(source), FrontendStatementKind::Return(lowered)) => {
            verify_optional_expression(lowerer, function, source.as_ref(), *lowered, diagnostics);
        }
        (
            StmtKind::If {
                branches,
                else_body,
            },
            FrontendStatementKind::If {
                branches: lowered_branches,
                else_body: lowered_else,
            },
        ) => {
            if branches.len() != lowered_branches.len()
                || else_body.is_some() != lowered_else.is_some()
            {
                diagnostics.push(lowerer.source_diagnostic("ramas if/else distintas de la fuente"));
            }
            for ((condition, body), (lowered_condition, lowered_body)) in
                branches.iter().zip(lowered_branches)
            {
                lowerer.verify_source_expression(
                    condition,
                    *lowered_condition,
                    function,
                    None,
                    diagnostics,
                );
                verify_source_statements(
                    lowerer,
                    function,
                    body,
                    lowered_body,
                    implicit_return,
                    diagnostics,
                );
            }
            if let (Some(source), Some(actual)) = (else_body, lowered_else) {
                verify_source_statements(
                    lowerer,
                    function,
                    source,
                    actual,
                    implicit_return,
                    diagnostics,
                );
            }
        }
        (
            StmtKind::While { cond, body },
            FrontendStatementKind::While {
                condition,
                body: lowered_body,
            },
        ) => {
            lowerer.verify_source_expression(cond, *condition, function, None, diagnostics);
            verify_source_statements(lowerer, function, body, lowered_body, false, diagnostics);
        }
        (
            StmtKind::For {
                pattern,
                mutable,
                iter,
                body,
            },
            FrontendStatementKind::For {
                pattern: lowered_pattern,
                mutable: lowered_mutable,
                iterable,
                body: lowered_body,
            },
        ) => {
            if mutable != lowered_mutable {
                diagnostics.push(lowerer.source_diagnostic("mutabilidad del for fue alterada"));
            }
            patterns::verify_pattern(lowerer, function, pattern, lowered_pattern, diagnostics);
            lowerer.verify_source_expression(iter, *iterable, function, None, diagnostics);
            verify_source_statements(lowerer, function, body, lowered_body, false, diagnostics);
        }
        (
            StmtKind::Match { scrutinee, arms },
            FrontendStatementKind::Match {
                scrutinee: lowered_scrutinee,
                arms: lowered_arms,
            },
        ) => {
            if arms.len() != lowered_arms.len() {
                diagnostics.push(lowerer.source_diagnostic("cantidad de brazos match alterada"));
            }
            lowerer.verify_source_expression(
                scrutinee,
                *lowered_scrutinee,
                function,
                None,
                diagnostics,
            );
            for (source_arm, (pattern, body)) in arms.iter().zip(lowered_arms) {
                patterns::verify_pattern(
                    lowerer,
                    function,
                    &source_arm.pattern,
                    pattern,
                    diagnostics,
                );
                verify_source_statements(
                    lowerer,
                    function,
                    &source_arm.body,
                    body,
                    implicit_return,
                    diagnostics,
                );
            }
        }
        (StmtKind::Break, FrontendStatementKind::Break)
        | (StmtKind::Continue, FrontendStatementKind::Continue) => {}
        (StmtKind::Expr(expression), FrontendStatementKind::Evaluate(value))
            if !implicit_return =>
        {
            lowerer.verify_source_expression(expression, *value, function, None, diagnostics);
        }
        (StmtKind::Expr(expression), FrontendStatementKind::Return(Some(value)))
            if implicit_return =>
        {
            lowerer.verify_source_expression(expression, *value, function, None, diagnostics);
        }
        _ => diagnostics.push(lowerer.source_diagnostic(format!(
            "la sentencia IR {:?} no corresponde a la sentencia fuente {:?}",
            lowered.kind, source.kind
        ))),
    }
}

fn verify_optional_expression(
    lowerer: &FunctionLowerer<'_>,
    function: &FrontendFunction,
    source: Option<&Expr>,
    lowered: Option<ValueId>,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    match (source, lowered) {
        (Some(source), Some(value)) => {
            lowerer.verify_source_expression(source, value, function, None, diagnostics);
        }
        (None, None) => {}
        _ => diagnostics
            .push(lowerer.source_diagnostic("el valor de retorno IR difiere de la fuente")),
    }
}
