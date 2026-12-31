use crate::frontend_model::{
    FrontendCallable, FrontendExpressionKind, FrontendFunction, ParamMode, Type, ValueId,
};
use crate::owner_model::{OwnerAction, OwnerOrigin};
use crate::ownership_cfg::{OwnershipInstruction, OwnershipOperation, OwnershipTerminator};
use crate::resource_ir::{ResourceIrError, ResourceSsaFunction};

pub(super) fn verify(
    source: &FrontendFunction,
    lowered: &ResourceSsaFunction,
    function_index: usize,
    errors: &mut Vec<ResourceIrError>,
) {
    let owner = &lowered.owner_model;
    let owner_bindings = source
        .expressions
        .iter()
        .filter(|expression| source_owns_value(source, expression.id))
        .map(|expression| (expression.id, &expression.ty))
        .collect::<Vec<_>>();
    if owner_bindings.len() != owner.value_bindings.len()
        || owner_bindings
            .iter()
            .zip(&owner.value_bindings)
            .any(|((value, ty), binding)| *value != binding.value || *ty != &binding.ty)
    {
        errors.push(error(
            source,
            "OwnerValueBinding no preserva identidades y tipos de valores propietarios",
        ));
    }

    if owner.blocks.len() != source.ownership_cfg.blocks.len()
        || owner
            .blocks
            .iter()
            .zip(&source.ownership_cfg.blocks)
            .any(|(owner, cfg)| owner.id != cfg.id || owner.terminator != cfg.terminator)
    {
        errors.push(error(
            source,
            "CFG de OwnerModel no preserva bloques y terminadores verificados",
        ));
    }
    verify_definitions(source, owner, function_index, errors);
    verify_terminal_transfers(source, lowered, errors);
    verify_call_transfers(source, lowered, errors);
}

fn verify_definitions(
    source: &FrontendFunction,
    owner: &crate::owner_model::OwnerFunction,
    function_index: usize,
    errors: &mut Vec<ResourceIrError>,
) {
    for definition in &owner.definitions {
        let identity_ok = definition.id.function == function_index as u32;
        let origin_ok = match &definition.origin {
            OwnerOrigin::OwnParameter { local } => {
                source
                    .params
                    .iter()
                    .any(|parameter| parameter.local == *local && parameter.mode == ParamMode::Own)
                    && source
                        .locals
                        .get(local.0 as usize)
                        .is_some_and(|item| item.ty == definition.ty)
            }
            OwnerOrigin::SsaValue { value } => {
                source_owns_value(source, *value)
                    && value_type(source, *value) == Some(&definition.ty)
            }
            OwnerOrigin::Field {
                value,
                parent,
                name,
            } => {
                value_type(source, *value) == Some(&definition.ty)
                    && matches!(source.expressions.get(value.0 as usize).map(|expression| &expression.kind),
                        Some(FrontendExpressionKind::Field { base, name: field })
                            if base == parent && field == name)
            }
            OwnerOrigin::LocalStorage { local, .. } => source
                .locals
                .get(local.0 as usize)
                .is_some_and(|item| item.id == *local && item.ty == definition.ty),
        };
        if !identity_ok || !origin_ok {
            errors.push(error(
                source,
                &format!(
                    "OwnerId {:?} no corresponde a su identidad/origen frontend",
                    definition.id
                ),
            ));
        }
    }
}

fn verify_terminal_transfers(
    source: &FrontendFunction,
    lowered: &ResourceSsaFunction,
    errors: &mut Vec<ResourceIrError>,
) {
    for (source_block, owner_block) in source
        .ownership_cfg
        .blocks
        .iter()
        .zip(&lowered.owner_model.blocks)
    {
        let expected = match &source_block.terminator {
            OwnershipTerminator::Return(Some(value)) if source_owns_value(source, *value) => {
                Some((*value, false))
            }
            OwnershipTerminator::Propagate { operand, .. }
                if source_owns_value(source, *operand) =>
            {
                Some((*operand, true))
            }
            _ => None,
        };
        if let Some((value, propagate)) = expected {
            let present = owner_block.actions.iter().any(|action| match action {
                OwnerAction::Return { value: actual, .. } => !propagate && *actual == value,
                OwnerAction::Propagate { operand, .. } => propagate && *operand == value,
                _ => false,
            });
            if !present {
                errors.push(error(
                    source,
                    &format!(
                        "OwnerModel no transfiere el valor propietario {value:?} al terminador"
                    ),
                ));
            }
        }
        if owner_block.actions.iter().any(|action| match action {
            OwnerAction::Return { .. } => {
                !matches!(&source_block.terminator, OwnershipTerminator::Return(_))
            }
            OwnerAction::Propagate { .. } => !matches!(
                &source_block.terminator,
                OwnershipTerminator::Propagate { .. }
            ),
            _ => false,
        }) {
            errors.push(error(
                source,
                "OwnerModel conserva una transferencia propietaria en una ruta no terminal compatible",
            ));
        }
    }
}

fn verify_call_transfers(
    source: &FrontendFunction,
    lowered: &ResourceSsaFunction,
    errors: &mut Vec<ResourceIrError>,
) {
    for block in &source.ownership_cfg.blocks {
        for instruction in &block.instructions {
            let OwnershipInstruction::Operation(OwnershipOperation::Invoke { call }) = instruction
            else {
                continue;
            };
            let Some(expression) = source.expressions.get(call.0 as usize) else {
                continue;
            };
            let FrontendExpressionKind::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } = &expression.kind
            else {
                continue;
            };
            let Some(name) = callable_name(source, callee) else {
                continue;
            };
            let collection_method = matches!(
                callee,
                FrontendCallable::Method { receiver, .. }
                    if matches!(type_head(value_type(source, *receiver)), Some("List" | "Map"))
            );
            let owner_block = lowered.owner_model.blocks.get(block.id as usize);
            for (index, argument) in arguments.iter().enumerate() {
                if argument_modes.get(index) != Some(&ParamMode::Own)
                    || !source_owns_value(source, *argument)
                    || matches!(callee, FrontendCallable::Named(callee) if callee.chars().next().is_some_and(char::is_uppercase))
                    || collection_method
                {
                    continue;
                }
                let expected_ty = expected_argument_types
                    .get(index)
                    .or_else(|| value_type(source, *argument));
                let exists = owner_block.is_some_and(|owner_block| {
                    owner_block.actions.iter().any(|action| matches!(action,
                        OwnerAction::TransferCall { call: actual_call, callee: actual_name, parameter_index: Some(actual_index), argument_type, .. }
                            if *actual_call == *call && actual_name == &name && *actual_index as usize == index && Some(argument_type) == expected_ty))
                });
                if !exists {
                    errors.push(error(
                        source,
                        &format!("OwnerModel omite la transferencia own del argumento {index} de '{name}'"),
                    ));
                }
            }
            if let (FrontendCallable::Method { receiver, .. }, Some(ParamMode::Own)) =
                (callee, receiver_mode)
            {
                if source_owns_value(source, *receiver)
                    && !matches!(
                        type_head(value_type(source, *receiver)),
                        Some("List" | "Map")
                    )
                {
                    let exists = owner_block.is_some_and(|owner_block| {
                        owner_block.actions.iter().any(|action| matches!(action,
                            OwnerAction::TransferCall { call: actual, parameter_index: None, .. } if *actual == *call))
                    });
                    if !exists {
                        errors.push(error(
                            source,
                            "OwnerModel omite la transferencia own del receptor",
                        ));
                    }
                }
            }
        }
    }
}

fn source_owns_value(source: &FrontendFunction, value: ValueId) -> bool {
    let Some(expression) = source.expressions.get(value.0 as usize) else {
        return false;
    };
    if !expression.ty.is_resource() {
        return false;
    }
    match &expression.kind {
        FrontendExpressionKind::Local(local) => source
            .params
            .iter()
            .find(|parameter| parameter.local == *local)
            .map(|parameter| parameter.mode == ParamMode::Own)
            .unwrap_or(true),
        FrontendExpressionKind::Field { base, .. } => source_owns_value(source, *base),
        FrontendExpressionKind::Index { .. } => false,
        _ => true,
    }
}

fn value_type(source: &FrontendFunction, value: ValueId) -> Option<&Type> {
    source
        .expressions
        .get(value.0 as usize)
        .filter(|expression| expression.id == value)
        .map(|expression| &expression.ty)
}

fn type_head(ty: Option<&Type>) -> Option<&str> {
    match ty? {
        Type::Vega { head, .. } | Type::Resource(head) => Some(head),
        _ => None,
    }
}

fn callable_name(source: &FrontendFunction, callable: &FrontendCallable) -> Option<String> {
    match callable {
        FrontendCallable::Named(name) => Some(name.clone()),
        FrontendCallable::Method { receiver, name } => Some(format!(
            "{}::{name}",
            type_head(value_type(source, *receiver)).unwrap_or("method")
        )),
        FrontendCallable::Value(value) => Some(format!("indirect#{}", value.0)),
    }
}

fn error(source: &FrontendFunction, message: &str) -> ResourceIrError {
    ResourceIrError {
        function: source.name.clone(),
        message: message.into(),
    }
}
