use crate::frontend_model::{
    FrontendAccess, FrontendCallable, FrontendExpression, FrontendExpressionKind,
};
use crate::resource_ir::{ResourceAccess, ResourceCallable, ResourceValue, ResourceValueOperation};

pub(super) fn matches(source: &FrontendExpression, lowered: &ResourceValue) -> bool {
    if source.id != lowered.id || source.ty != lowered.ty {
        return false;
    }
    let access_matches = matches!(
        (source.access, lowered.access),
        (FrontendAccess::Read, ResourceAccess::Read)
            | (FrontendAccess::Mut, ResourceAccess::Mut)
            | (FrontendAccess::Own, ResourceAccess::Own)
    );
    access_matches && kinds_match(&source.kind, &lowered.kind)
}

fn kinds_match(source: &FrontendExpressionKind, lowered: &ResourceValueOperation) -> bool {
    match (source, lowered) {
        (FrontendExpressionKind::Bool(a), ResourceValueOperation::Bool(b)) => a == b,
        (FrontendExpressionKind::I64(a), ResourceValueOperation::I64(b)) => a == b,
        (FrontendExpressionKind::F64Bits(a), ResourceValueOperation::F64Bits(b)) => a == b,
        (FrontendExpressionKind::String(a), ResourceValueOperation::String(b)) => a == b,
        (FrontendExpressionKind::Local(a), ResourceValueOperation::Local(b)) => a == b,
        (FrontendExpressionKind::Symbol(a), ResourceValueOperation::Symbol(b)) => a == b,
        (
            FrontendExpressionKind::Unary { op: a, operand: x },
            ResourceValueOperation::Unary { op: b, operand: y },
        ) => a == b && x == y,
        (
            FrontendExpressionKind::Binary {
                op: a,
                left: al,
                right: ar,
            },
            ResourceValueOperation::Binary {
                op: b,
                left: bl,
                right: br,
            },
        ) => a == b && al == bl && ar == br,
        (
            FrontendExpressionKind::Call {
                callee: a,
                arguments: aa,
                argument_modes: am,
                expected_argument_types: at,
                receiver_mode: arm,
            },
            ResourceValueOperation::Call {
                callee: b,
                arguments: ba,
                argument_modes: bm,
                expected_argument_types: bt,
                receiver_mode: brm,
            },
        ) => callable_matches(a, b) && aa == ba && am == bm && at == bt && arm == brm,
        (
            FrontendExpressionKind::Field { base: a, name: an },
            ResourceValueOperation::Field { base: b, name: bn },
        ) => a == b && an == bn,
        (
            FrontendExpressionKind::Index { base: a, index: ai },
            ResourceValueOperation::Index { base: b, index: bi },
        ) => a == b && ai == bi,
        (FrontendExpressionKind::Try(a), ResourceValueOperation::Try(b))
        | (FrontendExpressionKind::Await(a), ResourceValueOperation::Await(b)) => a == b,
        (
            FrontendExpressionKind::Lambda {
                parameters: a,
                body: ab,
            },
            ResourceValueOperation::Lambda {
                parameters: b,
                body: bb,
            },
        ) => a == b && ab == bb,
        (FrontendExpressionKind::List(a), ResourceValueOperation::List(b)) => a == b,
        (FrontendExpressionKind::Map(a), ResourceValueOperation::Map(b)) => a == b,
        _ => false,
    }
}

fn callable_matches(source: &FrontendCallable, lowered: &ResourceCallable) -> bool {
    match (source, lowered) {
        (FrontendCallable::Named(a), ResourceCallable::Named(b)) => a == b,
        (FrontendCallable::Value(a), ResourceCallable::Value(b)) => a == b,
        (
            FrontendCallable::Method {
                receiver: a,
                name: an,
            },
            ResourceCallable::Method {
                receiver: b,
                name: bn,
            },
        ) => a == b && an == bn,
        _ => false,
    }
}
