use super::super::*;
use super::LoweringState;
use crate::frontend_model::{FrontendCallable, FrontendExpressionKind, ValueId};

mod calls;
mod literals;

fn expression_children(kind: &FrontendExpressionKind) -> Vec<ValueId> {
    let mut children = Vec::new();
    match kind {
        FrontendExpressionKind::Unary { operand, .. }
        | FrontendExpressionKind::Try(operand)
        | FrontendExpressionKind::Await(operand) => children.push(*operand),
        FrontendExpressionKind::Binary { left, right, .. } => {
            children.extend([*left, *right]);
        }
        FrontendExpressionKind::Call {
            callee, arguments, ..
        } => {
            if let FrontendCallable::Method { receiver, .. } = callee {
                children.push(*receiver);
            }
            children.extend(arguments.iter().copied());
        }
        FrontendExpressionKind::Field { base, .. } => children.push(*base),
        FrontendExpressionKind::Index { base, index } => children.extend([*base, *index]),
        FrontendExpressionKind::Lambda { body, .. } => children.push(*body),
        FrontendExpressionKind::List(items) => children.extend(items.iter().copied()),
        FrontendExpressionKind::Map(entries) => {
            for (key, value) in entries {
                children.extend([*key, *value]);
            }
        }
        _ => {}
    }
    children
}

impl LoweringState<'_> {
    pub(super) fn emit_value(
        &mut self,
        id: ValueId,
        output: &mut Vec<ResourceInstruction>,
    ) -> Result<(), String> {
        if !self.emitted.insert(id) {
            return Ok(());
        }
        let expr = expression(self.function, id)?;
        for child in expression_children(&expr.kind) {
            self.emit_value(child, output)?;
        }
        let owner_slot = self
            .function
            .temporary_values
            .iter()
            .find_map(|(value, local)| (*value == id).then_some(*local));

        match &expr.kind {
            FrontendExpressionKind::String(_)
            | FrontendExpressionKind::List(_)
            | FrontendExpressionKind::Map(_) => {
                literals::emit_literal_value(self, &expr.kind, id, owner_slot, output)?;
            }
            FrontendExpressionKind::Call {
                callee: FrontendCallable::Named(_),
                ..
            } => calls::emit_named_constructor(expr, id, owner_slot, output)?,
            FrontendExpressionKind::Call {
                callee: FrontendCallable::Method { receiver, name },
                arguments,
                receiver_mode,
                ..
            } => {
                let receiver_type = &expression(self.function, *receiver)?.ty;
                let method = calls::MethodCall {
                    call: id,
                    receiver: *receiver,
                    name,
                    arguments,
                    receiver_mode: *receiver_mode,
                    owner_slot,
                    receiver_type,
                };
                calls::emit_method(self, &method, output)?;
            }
            _ => {}
        }
        Ok(())
    }
}
