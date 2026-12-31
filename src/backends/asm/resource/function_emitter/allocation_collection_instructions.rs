use super::imports::{
    fail, field, is_supported_list_type, is_supported_map_type, is_supported_struct_type,
    list_runtime_name, map_runtime_name, owner_kind, BTreeSet, FunctionEmitter, LocalId,
    ResourceInstruction, STRING_ACTIVE, STRING_HEAP, STRING_LEN, STRING_OWNER_FUNCTION,
    STRING_OWNER_INDEX, STRING_OWNER_KIND, STRING_PTR,
};
use crate::resource_ir::ResourceInstructionKind;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_allocation_collection_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        match instruction {
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::AllocateString {
                        allocation,
                        value,
                        owner_slot,
                        owner,
                        byte_len,
                        ..
                    },
                ..
            } => {
                let literal = self
                    .literals
                    .get(allocation)
                    .ok_or_else(|| fail(self.function, "literal String sin datos"))?;
                let destination = if let Some(local) = owner_slot {
                    self.frame.local(*local)?
                } else {
                    self.value_storage(*value)?
                };
                self.line(format!("leaq {}(%rip), %rax", literal.label));
                self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
                self.line(format!(
                    "movq ${}, {}",
                    byte_len,
                    field(destination, STRING_LEN)
                ));
                self.line(format!("movq $0, {}", field(destination, STRING_HEAP)));
                self.line(format!(
                    "movq ${}, {}",
                    owner.function,
                    field(destination, STRING_OWNER_FUNCTION)
                ));
                self.line(format!(
                    "movq ${}, {}",
                    owner.index,
                    field(destination, STRING_OWNER_INDEX)
                ));
                self.line(format!(
                    "movq ${}, {}",
                    owner_kind(owner.kind),
                    field(destination, STRING_OWNER_KIND)
                ));
                self.line(format!("movq $1, {}", field(destination, STRING_ACTIVE)));
                self.allocated_literals.insert(*value);
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::Allocate {
                        value,
                        owner_slot,
                        kind: crate::resource_ir::ContainerKind::Map,
                        capacity,
                        ..
                    },
                ..
            } => {
                let map_type = self.expression(*value)?.ty.clone();
                if !is_supported_map_type(&map_type) {
                    return Err(fail(
                        self.function,
                        format!("Allocate Map ASM no soportado: {map_type:?}"),
                    ));
                }
                let owner = self.owner_for(*value)?;
                let destination = owner_slot
                    .map(|local| self.frame.local(local))
                    .transpose()?
                    .unwrap_or(self.value_storage(*value)?);
                self.line(format!("leaq {}(%rbp), %rdi", destination));
                self.line(format!("movq ${capacity}, %rsi"));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
                self.line(format!("call {runtime}_init"));
                self.allocated_maps.insert(*value);
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::Allocate {
                        kind: crate::resource_ir::ContainerKind::List,
                        value,
                        owner_slot,
                        capacity,
                        ..
                    },
                ..
            } => {
                let list_type = self.expression(*value)?.ty.clone();
                if !is_supported_list_type(&list_type) {
                    return Err(fail(
                        self.function,
                        format!("Allocate List ASM no soportado: {list_type:?}"),
                    ));
                }
                let owner = self.owner_for(*value)?;
                let destination = owner_slot
                    .map(|local| self.frame.local(local))
                    .transpose()?
                    .unwrap_or(self.value_storage(*value)?);
                let runtime = list_runtime_name(&list_type).expect("supported List runtime");
                self.line(format!("leaq {}(%rbp), %rdi", destination));
                self.line(format!("movq ${capacity}, %rsi"));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                self.line(format!("call {runtime}_init"));
                self.allocated_lists.insert(*value);
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ConstructStruct {
                        value,
                        arguments,
                        owner_slot,
                        ..
                    },
                ..
            } => {
                let ty = self.expression(*value)?.ty.clone();
                if !is_supported_struct_type(&ty, self.drop_plans) {
                    return Err(fail(
                        self.function,
                        format!("ConstructStruct ASM no soportado: {ty:?}"),
                    ));
                }
                self.emit_struct_constructor(*value, &ty, arguments, *owner_slot, pending_moves)?;
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ConstructResult {
                        value,
                        variant,
                        payload,
                        owner_slot,
                    },
                ..
            } => {
                self.emit_construct_result(*value, variant, *payload, *owner_slot, pending_moves)?
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::MapInsert {
                        container,
                        key,
                        value,
                        key_id,
                        value_id,
                    },
                ..
            } => {
                self.emit_map_insert(*container, *key, *value, *key_id, *value_id, pending_moves)?
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::MapRead {
                        call,
                        container,
                        operation,
                        arguments,
                    },
                ..
            } => self.emit_map_read(*call, *container, *operation, arguments)?,
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListRead {
                        call,
                        container,
                        operation,
                        arguments,
                        signature,
                    },
                ..
            } => self.emit_list_read(*call, *container, *operation, arguments, signature)?,
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListClone {
                        call,
                        source,
                        owner_slot,
                    },
                ..
            } => self.emit_list_clone(*call, *source, *owner_slot)?,
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::MapClone {
                        call,
                        source,
                        owner_slot,
                    },
                ..
            } => self.emit_map_clone(*call, *source, *owner_slot)?,
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::MapMutate {
                        call,
                        container,
                        operation,
                        arguments,
                        inserted_key_id,
                        inserted_value_id,
                    },
                ..
            } => self.emit_map_mutate(
                *call,
                *container,
                *operation,
                arguments,
                (*inserted_key_id, *inserted_value_id),
                pending_moves,
            )?,
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListMutate {
                        call,
                        container,
                        operation,
                        arguments,
                        inserted_id,
                    },
                ..
            } => self.emit_list_mutate(
                *call,
                *container,
                *operation,
                arguments,
                *inserted_id,
                pending_moves,
            )?,
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListInsert {
                        container,
                        element,
                        id,
                    },
                ..
            } => self.emit_list_insert(*container, *element, *id, pending_moves)?,
            _ => {
                return Err(fail(
                    self.function,
                    "instruction dispatch inconsistente para allocation_collection ASM",
                ))
            }
        }
        Ok(())
    }
}
