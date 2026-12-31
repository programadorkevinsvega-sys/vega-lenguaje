use super::low_verifier_models::FunctionContext;
use super::{BinaryOp, BinarySemantics, BlockId, Diagnostic, Function, LocalDecl, LocalId, Type};

pub(super) fn valid_type(ty: &Type) -> bool {
    matches!(ty, Type::Unit | Type::Bool | Type::I64 | Type::F64)
}

pub(super) fn local_decl(function: &Function, local: LocalId) -> Option<&LocalDecl> {
    function.locals.get(local.0 as usize)
}

pub(super) struct BinaryCheck<'a> {
    pub(super) op: BinaryOp,
    pub(super) left: Option<&'a Type>,
    pub(super) right: Option<&'a Type>,
    pub(super) semantics: BinarySemantics,
}

pub(super) fn verify_binary_type(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    check: BinaryCheck<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    let BinaryCheck {
        op,
        left,
        right,
        semantics,
    } = check;
    let result = match (op, left, right, semantics) {
        (
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::Integer { .. },
        ) => Some(Type::I64),
        (
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::F64),
        (
            BinaryOp::Equal | BinaryOp::NotEqual,
            Some(left),
            Some(right),
            BinarySemantics::Equality,
        ) if left == right && left.is_copy() && !left.is_reference() => Some(Type::Bool),
        (
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::IntegerComparison,
        ) => Some(Type::Bool),
        (
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::Bool),
        _ => None,
    };

    if result.is_none() {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "operación binaria {:?} no admite {:?} y {:?} con semántica {:?}",
                op, left, right, semantics
            ),
        ));
    }
    result
}
