use super::super::LoweringState;
use crate::frontend_model::LocalId;
use crate::frontend_model::{FrontendExpressionKind, Type, ValueId};
use crate::resource_ir::{allocation_id, string_payload, ContainerKind, DynamicElementId};
use crate::resource_ir::{ElementRole, ResourceInstruction, ResourceInstructionKind};

pub(super) fn emit_literal_value(
    state: &LoweringState<'_>,
    kind: &FrontendExpressionKind,
    id: ValueId,
    owner_slot: Option<LocalId>,
    output: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    match kind {
        FrontendExpressionKind::String(value) => {
            if crate::resource_ir::expression(state.function, id)?.ty != Type::String {
                return Err(format!(
                    "literal String con tipo de recurso incompatible en ValueId {}",
                    id.0
                ));
            }
            let (bytes, byte_len) = string_payload(value)?;
            let owner = state
                .owner_model
                .value_bindings
                .iter()
                .find(|binding| binding.value == id && binding.ty == Type::String)
                .and_then(|binding| binding.owner)
                .ok_or_else(|| {
                    format!(
                        "String ValueId {} sin OwnerId canónico al bajar Resource SSA",
                        id.0
                    )
                })?;
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::AllocateString {
                    allocation: allocation_id(state.function_index, id),
                    value: id,
                    owner_slot,
                    owner,
                    bytes,
                    byte_len,
                    capacity: byte_len,
                },
            });
        }
        FrontendExpressionKind::List(items) => {
            let ty = &crate::resource_ir::expression(state.function, id)?.ty;
            if crate::resource_ir::type_head(ty) != Some("List") {
                return Err(format!(
                    "literal List con tipo incompatible en ValueId {}",
                    id.0
                ));
            }
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::Allocate {
                    allocation: allocation_id(state.function_index, id),
                    value: id,
                    owner_slot,
                    kind: ContainerKind::List,
                    capacity: u32::try_from(items.len())
                        .map_err(|_| "List literal excede el límite de IR".to_string())?,
                },
            });
            for (ordinal, element) in items.iter().enumerate() {
                output.push(ResourceInstruction {
                    result: None,
                    kind: ResourceInstructionKind::ListInsert {
                        container: id,
                        element: *element,
                        id: DynamicElementId {
                            container: id,
                            ordinal: u32::try_from(ordinal)
                                .map_err(|_| "demasiados elementos en List".to_string())?,
                            role: ElementRole::ListValue,
                        },
                    },
                });
            }
        }
        FrontendExpressionKind::Map(entries) => {
            let ty = &crate::resource_ir::expression(state.function, id)?.ty;
            if crate::resource_ir::type_head(ty) != Some("Map") {
                return Err(format!(
                    "literal Map con tipo incompatible en ValueId {}",
                    id.0
                ));
            }
            output.push(ResourceInstruction {
                result: None,
                kind: ResourceInstructionKind::Allocate {
                    allocation: allocation_id(state.function_index, id),
                    value: id,
                    owner_slot,
                    kind: ContainerKind::Map,
                    capacity: u32::try_from(entries.len())
                        .map_err(|_| "Map literal excede el límite de IR".to_string())?,
                },
            });
            for (ordinal, (key, value)) in entries.iter().enumerate() {
                let ordinal =
                    u32::try_from(ordinal).map_err(|_| "demasiadas entradas en Map".to_string())?;
                output.push(ResourceInstruction {
                    result: None,
                    kind: ResourceInstructionKind::MapInsert {
                        container: id,
                        key: *key,
                        value: *value,
                        key_id: DynamicElementId {
                            container: id,
                            ordinal,
                            role: ElementRole::MapKey,
                        },
                        value_id: DynamicElementId {
                            container: id,
                            ordinal,
                            role: ElementRole::MapValue,
                        },
                    },
                });
            }
        }
        _ => {}
    }
    Ok(())
}
