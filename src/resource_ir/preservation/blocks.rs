use crate::frontend_model::{FrontendExpressionKind, FrontendFunction, Type, ValueId};
use crate::ownership_cfg::{
    OwnershipBlock, OwnershipEvent, OwnershipInstruction, OwnershipOperation,
};
use crate::resource_ir::{
    mutation_element_id, ElementRole, ResourceBlock, ResourceInstructionKind, ResourceIrError,
};

pub(super) fn verify(
    function: &FrontendFunction,
    source: &OwnershipBlock,
    resource: &ResourceBlock,
    errors: &mut Vec<ResourceIrError>,
) {
    if source.id != resource.id || source.terminator != resource.terminator {
        errors.push(error(
            function,
            source.id,
            "bloque o terminador Resource SSA no preserva el Ownership CFG",
        ));
        return;
    }
    let mut position = 0;
    for expected in &source.instructions {
        let mut matched = false;
        while let Some(actual) = resource.instructions.get(position) {
            if anchor_matches(function, expected, &actual.kind) {
                position += 1;
                matched = true;
                break;
            }
            if super::materializations::justified(function, source, actual) {
                position += 1;
                continue;
            }
            errors.push(error(function, source.id, &format!(
                "instrucción Resource SSA {position} no corresponde al siguiente evento u operación verificada"
            )));
            return;
        }
        if !matched {
            errors.push(error(
                function,
                source.id,
                "falta una instrucción Resource SSA para el Ownership CFG",
            ));
            return;
        }
    }
    for (index, instruction) in resource.instructions.iter().enumerate().skip(position) {
        if !super::materializations::justified(function, source, instruction) {
            errors.push(error(
                function,
                source.id,
                &format!("instrucción Resource SSA extra sin origen verificado en índice {index}"),
            ));
            return;
        }
    }
}

fn anchor_matches(
    function: &FrontendFunction,
    source: &OwnershipInstruction,
    resource: &ResourceInstructionKind,
) -> bool {
    match (source, resource) {
        (
            OwnershipInstruction::Event(OwnershipEvent::Init { place }),
            ResourceInstructionKind::InitializeOwner { place: actual },
        )
        | (
            OwnershipInstruction::Event(OwnershipEvent::Read { place }),
            ResourceInstructionKind::ReadOwner { place: actual },
        )
        | (
            OwnershipInstruction::Event(OwnershipEvent::Move { place }),
            ResourceInstructionKind::MoveOwner { place: actual },
        ) => place == actual,
        (
            OwnershipInstruction::Event(OwnershipEvent::BorrowShared {
                loan,
                origin,
                holder,
            }),
            ResourceInstructionKind::BorrowOwner {
                place,
                loan: actual,
                holder: actual_holder,
                mutable: false,
            },
        ) => origin == place && loan == actual && holder == actual_holder,
        (
            OwnershipInstruction::Event(OwnershipEvent::BorrowMut {
                loan,
                origin,
                holder,
            }),
            ResourceInstructionKind::BorrowOwner {
                place,
                loan: actual,
                holder: actual_holder,
                mutable: true,
            },
        ) => origin == place && loan == actual && holder == actual_holder,
        (
            OwnershipInstruction::Event(OwnershipEvent::EndBorrow { loan }),
            ResourceInstructionKind::EndResourceBorrow {
                loan: actual,
                conditional: false,
            },
        )
        | (
            OwnershipInstruction::Event(OwnershipEvent::EndBorrowIfActive { loan }),
            ResourceInstructionKind::EndResourceBorrow {
                loan: actual,
                conditional: true,
            },
        ) => loan == actual,
        (
            OwnershipInstruction::Event(OwnershipEvent::Drop { place, ty }),
            ResourceInstructionKind::DropOwner {
                place: actual,
                ty: actual_ty,
                conditional: true,
            },
        ) => place == actual && ty == actual_ty,
        (
            OwnershipInstruction::Event(OwnershipEvent::AssumeVariant { place, variant }),
            ResourceInstructionKind::AssumeVariant {
                place: actual,
                variant: actual_variant,
            },
        ) => place == actual && variant == actual_variant,
        (OwnershipInstruction::Operation(operation), kind) => {
            operation_matches(function, operation, kind)
        }
        _ => false,
    }
}

fn operation_matches(
    function: &FrontendFunction,
    operation: &OwnershipOperation,
    resource: &ResourceInstructionKind,
) -> bool {
    match (operation, resource) {
        (
            OwnershipOperation::Declare { local, value },
            ResourceInstructionKind::AssignOwner {
                local: actual,
                value: actual_value,
                replaces_owner: false,
            },
        ) => local == actual && value == actual_value && owner_assignment(function, *local, *value),
        (
            OwnershipOperation::Declare { local, value },
            ResourceInstructionKind::AssignLocal {
                local: actual,
                value: actual_value,
            },
        ) => {
            local == actual && value == actual_value && !owner_assignment(function, *local, *value)
        }
        (
            OwnershipOperation::AssignLocal { local, value },
            ResourceInstructionKind::AssignOwner {
                local: actual,
                value: actual_value,
                replaces_owner: true,
            },
        ) => local == actual && value == actual_value && owner_assignment(function, *local, *value),
        (
            OwnershipOperation::AssignLocal { local, value },
            ResourceInstructionKind::AssignLocal {
                local: actual,
                value: actual_value,
            },
        ) => {
            local == actual && value == actual_value && !owner_assignment(function, *local, *value)
        }
        (
            OwnershipOperation::BindPattern { source, local },
            ResourceInstructionKind::BindPattern {
                source: actual,
                local: actual_local,
            },
        ) => source == actual && local == actual_local,
        (
            OwnershipOperation::AssignPlace { target, value },
            ResourceInstructionKind::AssignPlace {
                target: actual,
                value: actual_value,
            },
        ) => target == actual && value == actual_value && map_index(function, *target).is_none(),
        (
            OwnershipOperation::AssignPlace { target, value },
            ResourceInstructionKind::MapInsert {
                container,
                key,
                value: actual_value,
                key_id,
                value_id,
            },
        ) => map_index(function, *target).is_some_and(|(base, index)| {
            base == *container
                && index == *key
                && value == actual_value
                && *key_id == mutation_element_id(base, *target, ElementRole::MapKey)
                && *value_id == mutation_element_id(base, *target, ElementRole::MapValue)
        }),
        (OwnershipOperation::Invoke { call }, ResourceInstructionKind::Invoke { call: actual }) => {
            call == actual
        }
        (OwnershipOperation::Evaluate(value), ResourceInstructionKind::Evaluate(actual)) => {
            value == actual
        }
        _ => false,
    }
}

fn owner_assignment(
    function: &FrontendFunction,
    local: crate::frontend_model::LocalId,
    value: ValueId,
) -> bool {
    let local_ty = function.locals.get(local.0 as usize).map(|local| &local.ty);
    let value_ty = function
        .expressions
        .get(value.0 as usize)
        .map(|value| &value.ty);
    local_ty.is_some_and(super::super::resource_owner)
        || value_ty.is_some_and(super::super::resource_owner)
}

fn map_index(function: &FrontendFunction, target: ValueId) -> Option<(ValueId, ValueId)> {
    let expression = function.expressions.get(target.0 as usize)?;
    let FrontendExpressionKind::Index { base, index } = &expression.kind else {
        return None;
    };
    let base_ty = &function.expressions.get(base.0 as usize)?.ty;
    matches!(base_ty, Type::Vega { head, args, .. } if head == "Map" && args.len() == 2)
        .then_some((*base, *index))
}

fn error(function: &FrontendFunction, block: u32, message: &str) -> ResourceIrError {
    ResourceIrError {
        function: function.name.clone(),
        message: format!("block {block}: {message}"),
    }
}
