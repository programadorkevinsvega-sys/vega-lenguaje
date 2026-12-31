use super::super::LoweringState;
use crate::frontend_model::{
    FrontendCallable, FrontendExpression, FrontendExpressionKind, ParamMode, Type, ValueId,
};
use crate::resource_ir::{ResourceInstruction, ResourceInstructionKind};

mod list;
mod map;

pub(super) struct MethodCall<'a> {
    pub(super) call: ValueId,
    pub(super) receiver: ValueId,
    pub(super) name: &'a str,
    pub(super) arguments: &'a [ValueId],
    pub(super) receiver_mode: Option<ParamMode>,
    pub(super) owner_slot: Option<crate::frontend_model::LocalId>,
    pub(super) receiver_type: &'a Type,
}

pub(super) fn emit_named_constructor(
    expression: &FrontendExpression,
    id: ValueId,
    owner_slot: Option<crate::frontend_model::LocalId>,
    output: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    let FrontendExpressionKind::Call {
        callee: FrontendCallable::Named(name),
        arguments,
        ..
    } = &expression.kind
    else {
        return Ok(());
    };
    if matches!(
        &expression.ty,
        Type::Vega {
            head,
            args,
            ownership: crate::frontend_model::ValueOwnership::Owned
        } if head == "Result" && args.len() == 2 && matches!(name.as_str(), "Ok" | "Err")
    ) {
        let payload = arguments.first().copied().ok_or_else(|| {
            format!(
                "constructor Result::{} sin payload en ValueId {}",
                name, id.0
            )
        })?;
        if arguments.len() != 1 {
            return Err(format!(
                "constructor Result::{} requiere exactamente un payload",
                name
            ));
        }
        output.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::ConstructResult {
                value: id,
                variant: name.clone(),
                payload,
                owner_slot,
            },
        });
    } else if matches!(
        &expression.ty,
        Type::Vega {
            head,
            ownership: crate::frontend_model::ValueOwnership::Owned,
            ..
        } if head == name
    ) {
        output.push(ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::ConstructStruct {
                value: id,
                name: name.clone(),
                arguments: arguments.clone(),
                owner_slot,
            },
        });
    }
    Ok(())
}

pub(super) fn emit_method(
    state: &LoweringState<'_>,
    method: &MethodCall<'_>,
    output: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    match crate::resource_ir::type_head(method.receiver_type) {
        Some("List") => list::emit(state, method, output),
        Some("Map") => map::emit(state, method, output),
        _ => Ok(()),
    }
}
