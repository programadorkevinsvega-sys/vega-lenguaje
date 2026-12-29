use super::*;

pub(super) fn verify_values(function: &ResourceSsaFunction, errors: &mut Vec<ResourceIrError>) {
    for (index, value) in function.values.iter().enumerate() {
        let mut invalid = value.id.0 as usize != index;
        let child_exists = |child: ValueId| {
            function
                .values
                .get(child.0 as usize)
                .is_some_and(|candidate| candidate.id == child)
        };
        let valid_kind = match &value.kind {
            ResourceValueOperation::Bool(_) => value.ty == Type::Bool,
            ResourceValueOperation::I64(_) => value.ty == Type::I64,
            ResourceValueOperation::F64Bits(_) => value.ty == Type::F64,
            ResourceValueOperation::String(_) => value.ty == Type::String,
            ResourceValueOperation::Local(local) => function
                .locals
                .get(local.0 as usize)
                .is_some_and(|(id, ty, _)| id == local && ty == &value.ty),
            ResourceValueOperation::Symbol(_) => true,
            ResourceValueOperation::Unary { operand, .. }
            | ResourceValueOperation::Try(operand)
            | ResourceValueOperation::Await(operand) => child_exists(*operand),
            ResourceValueOperation::Binary { left, right, .. } => {
                child_exists(*left) && child_exists(*right)
            }
            ResourceValueOperation::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                ..
            } => {
                let receiver_exists = match callee {
                    ResourceCallable::Method { receiver, .. } => child_exists(*receiver),
                    ResourceCallable::Value(callee) => child_exists(*callee),
                    ResourceCallable::Named(_) => true,
                };
                receiver_exists
                    && arguments.iter().all(|argument| child_exists(*argument))
                    && arguments.len() == argument_modes.len()
                    && arguments.len() == expected_argument_types.len()
                    && arguments
                        .iter()
                        .zip(argument_modes.iter().zip(expected_argument_types))
                        .all(|(argument, (mode, expected))| {
                            (*mode == ParamMode::Read && *expected == Type::AnyRead)
                                || function.values[argument.0 as usize].ty == *expected
                        })
            }
            ResourceValueOperation::Field { base, .. } => child_exists(*base),
            ResourceValueOperation::Index { base, index } => {
                child_exists(*base) && child_exists(*index)
            }
            ResourceValueOperation::Lambda { body, .. } => child_exists(*body),
            ResourceValueOperation::List(items) => items.iter().all(|item| child_exists(*item)),
            ResourceValueOperation::Map(entries) => entries
                .iter()
                .all(|(key, value)| child_exists(*key) && child_exists(*value)),
        };
        invalid |= !valid_kind;
        if invalid {
            errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: format!(
                        "Resource ValueId {} tiene tipo, identidad o referencias inconsistentes: {:?} {:?}",
                        value.id.0, value.ty, value.kind
                    ),
                });
        }
    }
}
