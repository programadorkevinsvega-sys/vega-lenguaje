pub(in crate::verified_ir) fn frontend_error(
    function: &FrontendFunction,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic {
        function: function.name.clone(),
        block: None,
        instruction: None,
        message: message.into(),
    }
}

pub(in crate::verified_ir) fn frontend_expr(
    function: &FrontendFunction,
    id: ValueId,
) -> Option<&FrontendExpression> {
    let expression = function.expressions.get(id.0 as usize)?;
    (expression.id == id).then_some(expression)
}

pub(in crate::verified_ir) fn frontend_head(ty: &Type) -> Option<&str> {
    match ty {
        Type::Vega { head, .. } => Some(head),
        Type::String => Some("String"),
        Type::Bool => Some("Bool"),
        Type::I64 => Some("Int"),
        Type::F64 => Some("Float"),
        Type::Unit => Some("Unit"),
        _ => None,
    }
}

pub(in crate::verified_ir) fn frontend_matches(actual: &Type, expected: &Type) -> bool {
    actual == expected || matches!(actual, Type::Unknown(_)) || matches!(expected, Type::Unknown(_))
}
use super::super::{Diagnostic, FrontendExpression, FrontendFunction, Type, ValueId};
