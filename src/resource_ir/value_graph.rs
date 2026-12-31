use super::{ResourceCallable, ResourceValueOperation};
use crate::frontend_model::ValueId;

impl ResourceValueOperation {
    pub(crate) fn operands(&self) -> Vec<ValueId> {
        match self {
            Self::Unary { operand, .. } | Self::Try(operand) | Self::Await(operand) => {
                vec![*operand]
            }
            Self::Binary { left, right, .. } => vec![*left, *right],
            Self::Call {
                callee, arguments, ..
            } => {
                let mut operands = Vec::with_capacity(arguments.len() + 1);
                match callee {
                    ResourceCallable::Value(value) => operands.push(*value),
                    ResourceCallable::Method { receiver, .. } => operands.push(*receiver),
                    ResourceCallable::Named(_) => {}
                }
                operands.extend(arguments.iter().copied());
                operands
            }
            Self::Field { base, .. } => vec![*base],
            Self::Index { base, index } => vec![*base, *index],
            Self::Lambda { body, .. } => vec![*body],
            Self::List(values) => values.clone(),
            Self::Map(entries) => entries
                .iter()
                .flat_map(|(key, value)| [*key, *value])
                .collect(),
            Self::Bool(_)
            | Self::I64(_)
            | Self::F64Bits(_)
            | Self::String(_)
            | Self::Local(_)
            | Self::Symbol(_) => Vec::new(),
        }
    }

    pub(crate) fn evaluation_operands(&self) -> Vec<ValueId> {
        match self {
            Self::Unary { operand, .. } => vec![*operand],
            Self::Binary { left, right, .. } => vec![*left, *right],
            Self::Call {
                callee, arguments, ..
            } => {
                let mut operands = Vec::with_capacity(arguments.len() + 1);
                match callee {
                    ResourceCallable::Value(value) => operands.push(*value),
                    ResourceCallable::Method { receiver, .. } => operands.push(*receiver),
                    ResourceCallable::Named(_) => {}
                }
                operands.extend(arguments.iter().copied());
                operands
            }
            Self::Index { index, .. } => vec![*index],
            Self::Bool(_)
            | Self::I64(_)
            | Self::F64Bits(_)
            | Self::String(_)
            | Self::Local(_)
            | Self::Symbol(_)
            | Self::Field { .. }
            | Self::Try(_)
            | Self::Await(_)
            | Self::Lambda { .. }
            | Self::List(_)
            | Self::Map(_) => Vec::new(),
        }
    }
}
