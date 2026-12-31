use crate::frontend_model::{
    FrontendCallable, FrontendExpression, FrontendExpressionKind, FrontendFunction, ValueId,
};
use crate::ownership_cfg::{
    OwnershipBlock, OwnershipEvent, OwnershipInstruction, OwnershipOperation,
};
use crate::resource_ir::{
    ContainerKind, ElementRole, ResourceInstruction, ResourceInstructionKind,
};

pub(super) fn justified(
    function: &FrontendFunction,
    block: &OwnershipBlock,
    instruction: &ResourceInstruction,
) -> bool {
    match &instruction.kind {
        ResourceInstructionKind::Evaluate(value) => replacement_evaluation(function, block, *value),
        ResourceInstructionKind::Allocate {
            value,
            kind,
            capacity,
            owner_slot,
            ..
        } => {
            expression(function, *value).is_some_and(|expression| match (&expression.kind, kind) {
                (FrontendExpressionKind::List(items), ContainerKind::List) => {
                    items.len() == *capacity as usize
                        && owner_slot_matches(function, *value, *owner_slot)
                }
                (FrontendExpressionKind::Map(entries), ContainerKind::Map) => {
                    entries.len() == *capacity as usize
                        && owner_slot_matches(function, *value, *owner_slot)
                }
                _ => false,
            })
        }
        ResourceInstructionKind::AllocateString {
            value,
            bytes,
            byte_len,
            capacity,
            owner_slot,
            ..
        } => expression(function, *value).is_some_and(|expression| match &expression.kind {
            FrontendExpressionKind::String(text) => {
                bytes == text.as_bytes()
                    && *byte_len as usize == text.len()
                    && *capacity == *byte_len
                    && owner_slot_matches(function, *value, *owner_slot)
            }
            _ => false,
        }),
        ResourceInstructionKind::ConstructStruct {
            value,
            name,
            arguments,
            owner_slot,
        } => expression(function, *value).is_some_and(|expression| {
            owner_slot_matches(function, *value, *owner_slot)
                && matches!(&expression.kind, FrontendExpressionKind::Call {
                        callee: FrontendCallable::Named(callee), arguments: actual, ..
                    } if callee == name && actual == arguments)
        }),
        ResourceInstructionKind::ConstructResult {
            value,
            variant,
            payload,
            owner_slot,
        } => expression(function, *value).is_some_and(|expression| {
            owner_slot_matches(function, *value, *owner_slot)
                && matches!(&expression.kind, FrontendExpressionKind::Call {
                        callee: FrontendCallable::Named(callee), arguments, ..
                    } if callee == variant && arguments.as_slice() == [*payload])
        }),
        ResourceInstructionKind::ListInsert {
            container,
            element,
            id,
        } => expression(function, *container).is_some_and(|expression| match &expression.kind {
            FrontendExpressionKind::List(items) => {
                items.get(id.ordinal as usize) == Some(element)
                    && id.container == *container
                    && id.role == ElementRole::ListValue
            }
            _ => false,
        }),
        ResourceInstructionKind::MapInsert {
            container,
            key,
            value,
            key_id,
            value_id,
        } => expression(function, *container).is_some_and(|expression| match &expression.kind {
            FrontendExpressionKind::Map(entries) => {
                entries.get(key_id.ordinal as usize) == Some(&(*key, *value))
                    && key_id.container == *container
                    && value_id.container == *container
                    && key_id.ordinal == value_id.ordinal
                    && key_id.role == ElementRole::MapKey
                    && value_id.role == ElementRole::MapValue
            }
            _ => false,
        }),
        ResourceInstructionKind::ListClone {
            call,
            source,
            owner_slot,
        }
        | ResourceInstructionKind::MapClone {
            call,
            source,
            owner_slot,
        } => {
            owner_slot_matches(function, *call, *owner_slot)
                && method_call(function, *call).is_some_and(|(receiver, name, args)| {
                    receiver == *source && name == "clone" && args.is_empty()
                })
        }
        ResourceInstructionKind::MapRead {
            call,
            container,
            arguments,
            operation,
        } => method_matches(
            function,
            *call,
            *container,
            arguments,
            map_read_name(*operation),
        ),
        ResourceInstructionKind::ListRead {
            call,
            container,
            arguments,
            operation,
            ..
        } => {
            let expected = match operation {
                crate::resource_ir::ListReadOperation::Get => "get",
            };
            method_matches(function, *call, *container, arguments, expected)
        }
        ResourceInstructionKind::ListMutate {
            call,
            container,
            arguments,
            operation,
            ..
        } => method_matches(
            function,
            *call,
            *container,
            arguments,
            list_mutate_name(*operation),
        ),
        ResourceInstructionKind::MapMutate {
            call,
            container,
            arguments,
            operation,
            ..
        } => method_matches(
            function,
            *call,
            *container,
            arguments,
            map_mutate_name(*operation),
        ),
        _ => false,
    }
}

fn replacement_evaluation(
    function: &FrontendFunction,
    block: &OwnershipBlock,
    value: ValueId,
) -> bool {
    block
        .instructions
        .iter()
        .enumerate()
        .any(|(index, instruction)| {
            let OwnershipInstruction::Event(OwnershipEvent::Drop {
                place,
                ty: crate::frontend_model::Type::String,
            }) = instruction
            else {
                return false;
            };
            let assigned = block.instructions[index + 1..]
                .iter()
                .find_map(|instruction| match instruction {
                    OwnershipInstruction::Operation(OwnershipOperation::AssignLocal {
                        local,
                        value,
                    }) => Some((*local, *value)),
                    _ => None,
                });
            assigned == Some((place.local, value)) && expression(function, value).is_some()
        })
}

fn owner_slot_matches(
    function: &FrontendFunction,
    value: ValueId,
    actual: Option<crate::frontend_model::LocalId>,
) -> bool {
    let expected = function
        .temporary_values
        .iter()
        .find_map(|(candidate, local)| (*candidate == value).then_some(*local));
    expected == actual
}

fn expression(function: &FrontendFunction, value: ValueId) -> Option<&FrontendExpression> {
    function
        .expressions
        .get(value.0 as usize)
        .filter(|expression| expression.id == value)
}

fn method_call(function: &FrontendFunction, value: ValueId) -> Option<(ValueId, &str, &[ValueId])> {
    let FrontendExpressionKind::Call {
        callee: FrontendCallable::Method { receiver, name },
        arguments,
        ..
    } = &expression(function, value)?.kind
    else {
        return None;
    };
    Some((*receiver, name, arguments))
}

fn method_matches(
    function: &FrontendFunction,
    call: ValueId,
    container: ValueId,
    arguments: &[ValueId],
    expected: &str,
) -> bool {
    method_call(function, call).is_some_and(|(receiver, name, actual)| {
        receiver == container && name == expected && actual == arguments
    })
}

fn map_read_name(operation: crate::resource_ir::MapReadOperation) -> &'static str {
    match operation {
        crate::resource_ir::MapReadOperation::Get => "get",
        crate::resource_ir::MapReadOperation::ContainsKey => "contains_key",
        crate::resource_ir::MapReadOperation::Keys => "keys",
        crate::resource_ir::MapReadOperation::Values => "values",
        crate::resource_ir::MapReadOperation::Len => "len",
        crate::resource_ir::MapReadOperation::IsEmpty => "is_empty",
    }
}

fn list_mutate_name(operation: crate::resource_ir::ListOperation) -> &'static str {
    match operation {
        crate::resource_ir::ListOperation::Push => "push",
        crate::resource_ir::ListOperation::Insert => "insert",
        crate::resource_ir::ListOperation::Remove => "remove",
        crate::resource_ir::ListOperation::Pop => "pop",
        crate::resource_ir::ListOperation::Clear => "clear",
        crate::resource_ir::ListOperation::Truncate => "truncate",
    }
}

fn map_mutate_name(operation: crate::resource_ir::MapOperation) -> &'static str {
    match operation {
        crate::resource_ir::MapOperation::Insert => "insert",
        crate::resource_ir::MapOperation::Remove => "remove",
        crate::resource_ir::MapOperation::Clear => "clear",
    }
}
