use crate::ast::{BinOp, Expr, Literal, UnOp};
use crate::checker::OwnershipAccess;
use crate::verified_ir::{
    FrontendBinaryOp, FrontendCallable, FrontendExpression, FrontendExpressionKind,
    FrontendFunction, ParamMode, ValueId,
};

use super::super::FunctionLowerer;

pub(super) fn verify_source_expression(
    lowerer: &FunctionLowerer<'_>,
    source: &Expr,
    value: ValueId,
    function: &FrontendFunction,
    override_access: Option<OwnershipAccess>,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    let Some(lowered) = function.expressions.get(value.0 as usize) else {
        diagnostics.push(lowerer.source_diagnostic(format!(
            "la expresión fuente {:?} no tiene ValueId IR válido",
            source
        )));
        return;
    };
    if lowered.id != value {
        diagnostics.push(lowerer.source_diagnostic("ValueId IR no coincide con su posición"));
    }

    match lowerer.source_expression_type(source) {
        Some(expected) if expected != lowered.ty => {
            diagnostics.push(lowerer.source_diagnostic(format!(
                "tipo de expresión IR {:?} distinto del hecho de typeck {:?}",
                lowered.ty, expected
            )))
        }
        None if !matches!(source, Expr::Name(_)) => {
            diagnostics.push(lowerer.source_diagnostic(format!(
                "typeck no produjo tipo para la expresión fuente {:?}",
                source
            )))
        }
        _ => {}
    }
    match lowerer.expected_access(source, override_access) {
        Ok(expected) if expected != lowered.access => {
            diagnostics.push(lowerer.source_diagnostic(format!(
                "acceso IR {:?} distinto del hecho de ownership {:?}",
                lowered.access, expected
            )))
        }
        Err(error) => diagnostics.push(error),
        _ => {}
    }

    let child = |source: &Expr,
                 value: ValueId,
                 override_access: Option<OwnershipAccess>,
                 diagnostics: &mut Vec<crate::verified_ir::Diagnostic>| {
        verify_source_expression(
            lowerer,
            source,
            value,
            function,
            override_access,
            diagnostics,
        );
    };
    match (source, &lowered.kind) {
        (Expr::Lit(Literal::Bool(left)), FrontendExpressionKind::Bool(right)) if left == right => {}
        (Expr::Lit(Literal::Int(left)), FrontendExpressionKind::I64(right)) if left == right => {}
        (Expr::Lit(Literal::Float(left)), FrontendExpressionKind::F64Bits(right))
            if left.to_bits() == *right => {}
        (Expr::Lit(Literal::Str(left)), FrontendExpressionKind::String(right)) if left == right => {
        }
        (Expr::Name(name), FrontendExpressionKind::Local(local)) => {
            if !function
                .locals
                .get(local.0 as usize)
                .is_some_and(|binding| binding.name == *name)
            {
                diagnostics.push(lowerer.source_diagnostic(format!(
                    "el nombre fuente '{name}' se enlazó a otro local"
                )));
            }
        }
        (Expr::Name(name), FrontendExpressionKind::Symbol(symbol)) if name == symbol => {}
        (
            Expr::Unary { op, expr },
            FrontendExpressionKind::Unary {
                op: lowered_op,
                operand,
            },
        ) if unary_op(*op) == *lowered_op => child(expr, *operand, None, diagnostics),
        (
            Expr::Binary { op, lhs, rhs },
            FrontendExpressionKind::Binary {
                op: lowered_op,
                left,
                right,
            },
        ) if binary_op(*op) == *lowered_op => {
            child(lhs, *left, None, diagnostics);
            child(rhs, *right, None, diagnostics);
        }
        (Expr::Call { callee, args }, FrontendExpressionKind::Call { .. }) => {
            verify_call(lowerer, callee, args, lowered, function, diagnostics);
        }
        (
            Expr::Field { obj, name },
            FrontendExpressionKind::Field {
                base,
                name: lowered_name,
            },
        ) if name == lowered_name => child(obj, *base, Some(OwnershipAccess::Read), diagnostics),
        (
            Expr::Index { obj, index },
            FrontendExpressionKind::Index {
                base,
                index: lowered_index,
            },
        ) => {
            child(obj, *base, Some(OwnershipAccess::Read), diagnostics);
            child(index, *lowered_index, None, diagnostics);
        }
        (Expr::Try(inner), FrontendExpressionKind::Try(value))
        | (Expr::Await(inner), FrontendExpressionKind::Await(value)) => {
            child(inner, *value, None, diagnostics)
        }
        (
            Expr::Lambda { params, body },
            FrontendExpressionKind::Lambda {
                parameters,
                body: lowered_body,
            },
        ) if params == parameters => child(body, *lowered_body, None, diagnostics),
        (Expr::List(items), FrontendExpressionKind::List(values))
            if items.len() == values.len() =>
        {
            for (item, value) in items.iter().zip(values) {
                child(item, *value, None, diagnostics);
            }
        }
        (Expr::Map(entries), FrontendExpressionKind::Map(values))
            if entries.len() == values.len() =>
        {
            for ((key, item), (lowered_key, lowered_item)) in entries.iter().zip(values) {
                child(key, *lowered_key, None, diagnostics);
                child(item, *lowered_item, None, diagnostics);
            }
        }
        _ => diagnostics.push(lowerer.source_diagnostic(format!(
            "la forma de la expresión IR {:?} no corresponde a la expresión fuente {:?}",
            lowered.kind, source
        ))),
    }
}

fn verify_call(
    lowerer: &FunctionLowerer<'_>,
    source_callee: &Expr,
    source_args: &[crate::ast::Arg],
    lowered: &FrontendExpression,
    function: &FrontendFunction,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    let FrontendExpressionKind::Call {
        callee,
        arguments,
        argument_modes,
        expected_argument_types,
        receiver_mode,
    } = &lowered.kind
    else {
        unreachable!("caller checked FrontendExpressionKind::Call");
    };
    if source_args.len() != arguments.len()
        || source_args.len() != argument_modes.len()
        || source_args.len() != expected_argument_types.len()
    {
        diagnostics.push(lowerer.source_diagnostic("la aridad de la llamada IR cambió"));
        return;
    }

    match (source_callee, callee) {
        (Expr::Name(name), FrontendCallable::Named(actual))
            if name == actual && receiver_mode.is_none() => {}
        (Expr::Name(_), FrontendCallable::Value(value)) => {
            if receiver_mode.is_some() {
                diagnostics.push(lowerer.source_diagnostic("modo inválido del callee local"));
            }
            verify_source_expression(
                lowerer,
                source_callee,
                *value,
                function,
                Some(OwnershipAccess::Read),
                diagnostics,
            );
        }
        (
            Expr::Field { obj, name },
            FrontendCallable::Method {
                receiver,
                name: actual,
            },
        ) if name == actual => {
            verify_source_expression(lowerer, obj, *receiver, function, None, diagnostics);
            match lowerer.expected_mode(obj) {
                Ok(expected) if Some(expected) != *receiver_mode => diagnostics
                    .push(lowerer.source_diagnostic("el modo del receptor no conserva ownership")),
                Err(error) => diagnostics.push(error),
                _ => {}
            }
        }
        (Expr::Field { obj, name }, FrontendCallable::Named(actual))
            if receiver_mode.is_none()
                && matches!(&**obj, Expr::Name(module) if actual == &format!("{module}::{name}") ) =>
            {}
        (other, FrontendCallable::Value(value)) => {
            verify_source_expression(lowerer, other, *value, function, None, diagnostics);
            if receiver_mode.is_some() {
                diagnostics
                    .push(lowerer.source_diagnostic(
                        "un callee indirecto no debe adquirir modo de receptor",
                    ));
            }
        }
        _ => diagnostics.push(lowerer.source_diagnostic(format!(
            "callee IR {:?} no corresponde al callee fuente {:?}",
            callee, source_callee
        ))),
    }

    for (index, (argument, value)) in source_args.iter().zip(arguments).enumerate() {
        verify_source_expression(
            lowerer,
            &argument.value,
            *value,
            function,
            None,
            diagnostics,
        );
        let expected_mode = match lowerer.expected_mode(&argument.value) {
            Ok(mode) => mode,
            Err(error) => {
                diagnostics.push(error);
                continue;
            }
        };
        if argument_modes[index] != expected_mode
            || (argument.mutable && expected_mode != ParamMode::Mut)
        {
            diagnostics.push(lowerer.source_diagnostic(format!(
                "el modo del argumento {index} no conserva el hecho de ownership"
            )));
        }
        let key = lowerer.fact_key(&argument.value);
        let expected_type =
            match (
                lowerer.type_facts.expected_argument_types.get(&key),
                lowerer.type_facts.expected_argument_kinds.get(&key),
            ) {
                (Some(ty), Some(kind)) => lowerer.checked_argument_type(ty, expected_mode, *kind),
                _ => {
                    diagnostics.push(lowerer.source_diagnostic(
                        "typeck no produjo tipo esperado para el argumento fuente",
                    ));
                    continue;
                }
            };
        if expected_argument_types[index] != expected_type {
            diagnostics.push(lowerer.source_diagnostic(format!(
                "el tipo esperado del argumento {index} difiere del hecho de typeck"
            )));
        }
    }
}

fn unary_op(op: UnOp) -> crate::verified_ir::UnaryOp {
    match op {
        UnOp::Neg => crate::verified_ir::UnaryOp::Negate,
        UnOp::Not => crate::verified_ir::UnaryOp::Not,
    }
}

fn binary_op(op: BinOp) -> FrontendBinaryOp {
    match op {
        BinOp::Add => FrontendBinaryOp::Add,
        BinOp::Sub => FrontendBinaryOp::Sub,
        BinOp::Mul => FrontendBinaryOp::Mul,
        BinOp::Div => FrontendBinaryOp::Div,
        BinOp::Rem => FrontendBinaryOp::Rem,
        BinOp::Eq => FrontendBinaryOp::Eq,
        BinOp::Ne => FrontendBinaryOp::Ne,
        BinOp::Lt => FrontendBinaryOp::Lt,
        BinOp::Le => FrontendBinaryOp::Le,
        BinOp::Gt => FrontendBinaryOp::Gt,
        BinOp::Ge => FrontendBinaryOp::Ge,
        BinOp::And => FrontendBinaryOp::And,
        BinOp::Or => FrontendBinaryOp::Or,
    }
}
