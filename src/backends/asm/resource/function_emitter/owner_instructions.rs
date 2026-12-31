use super::imports::{
    fail, field, frame_width, is_error_type, is_supported_list_type, is_supported_map_type,
    is_supported_option_type, is_supported_result_type, is_supported_struct_type, layout_type,
    BTreeSet, FunctionEmitter, LocalId, OwnershipTerminator, ParamMode, ResourceInstruction, Type,
    ValueId, LIST_I64_ACTIVE, MAP_I64_ACTIVE, STRING_ACTIVE,
};
use crate::resource_ir::ResourceInstructionKind;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_owner_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
        block: u32,
        instruction_index: usize,
    ) -> Result<(), String> {
        match instruction {
            ResourceInstruction {
                kind: ResourceInstructionKind::MoveOwner { place },
                ..
            } => {
                let ty = &self.local_type(place.local)?.1;
                let projected_struct_field = !place.projections.is_empty()
                    && (is_supported_struct_type(ty, self.drop_plans)
                        || is_supported_result_type(ty, self.drop_plans))
                    && self
                        .local_place_location(place.local, &place.projections)
                        .is_ok();
                if (!place.projections.is_empty() && !projected_struct_field)
                    || (place.projections.is_empty()
                        && ty != &Type::String
                        && !is_error_type(ty)
                        && !is_supported_map_type(ty)
                        && !is_supported_list_type(ty)
                        && !is_supported_option_type(ty)
                        && !is_supported_result_type(ty, self.drop_plans)
                        && !is_supported_struct_type(ty, self.drop_plans))
                {
                    return Err(fail(
                        self.function,
                        "MoveOwner ASM no tiene layout para esta raíz o proyección",
                    ));
                }
                if self.local_type(place.local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                if place.projections.is_empty() {
                    pending_moves.insert(place.local);
                }
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::DropOwner {
                        place,
                        ty,
                        conditional,
                    },
                ..
            } => {
                let (field_offset, field_ty) = if place.projections.is_empty() {
                    (0, ty.clone())
                } else {
                    self.local_place_location(place.local, &place.projections)?
                };
                let projected_struct_field = !place.projections.is_empty();
                if (projected_struct_field && field_ty != *ty)
                    || (place.projections.is_empty()
                        && *ty != Type::String
                        && !is_error_type(ty)
                        && !is_supported_map_type(ty)
                        && !is_supported_list_type(ty)
                        && !is_supported_option_type(ty)
                        && !is_supported_result_type(ty, self.drop_plans)
                        && !is_supported_struct_type(ty, self.drop_plans))
                {
                    return Err(fail(
                        self.function,
                        "DropOwner ASM no tiene layout para esta raíz o proyección",
                    ));
                }
                if matches!(terminator, OwnershipTerminator::Return(Some(value)) if self.returns_from_local(*value, place.local))
                    || matches!(terminator, OwnershipTerminator::Propagate { operand, .. } if self.returns_from_local(*operand, place.local))
                {
                    return Ok(());
                }
                let base = self.frame.local(place.local)? + field_offset;
                if *ty == Type::String || is_error_type(ty) {
                    self.emit_drop(base, block, instruction_index, *conditional);
                } else if is_supported_map_type(ty) {
                    self.emit_map_drop(base, ty, block, instruction_index, *conditional);
                } else if is_supported_list_type(ty) {
                    self.emit_list_drop(base, ty, block, instruction_index, *conditional);
                } else if is_supported_struct_type(ty, self.drop_plans) {
                    let layout = layout_type(ty)
                        .ok_or_else(|| fail(self.function, "Struct Drop sin layout"))?;
                    self.emit_struct_drop_layout(
                        base,
                        &layout,
                        block,
                        instruction_index,
                        *conditional,
                    )?;
                } else if is_supported_result_type(ty, self.drop_plans) {
                    self.emit_result_drop(base, ty, block, instruction_index, *conditional)?;
                } else {
                    self.emit_option_drop(base, ty, block, instruction_index, *conditional)?;
                }
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::AssignOwner {
                        local,
                        value,
                        replaces_owner,
                    },
                ..
            } => {
                let local_ty = self.local_type(*local)?.1.clone();
                let value_ty = &self.expression(*value)?.ty;
                if &local_ty != value_ty
                    || self.local_type(*local)?.2 == Some(ParamMode::Read)
                    || (!local_ty.is_resource()
                        && !matches!(&local_ty, Type::I64 | Type::Bool)
                        && !is_supported_option_type(&local_ty))
                    || (local_ty.is_resource()
                        && local_ty != Type::String
                        && !is_error_type(&local_ty)
                        && !is_supported_map_type(&local_ty)
                        && !is_supported_list_type(&local_ty)
                        && !is_supported_option_type(&local_ty)
                        && !is_supported_result_type(&local_ty, self.drop_plans)
                        && !is_supported_struct_type(&local_ty, self.drop_plans))
                {
                    return Err(fail(
                        self.function,
                        format!(
                            "AssignOwner no soportado o incompatible, obtuvo local {local_ty:?} y valor {value_ty:?}"
                        ),
                    ));
                }
                if !local_ty.is_resource() {
                    self.emit_expression(*value, pending_moves)?;
                    for index in 0..frame_width(&local_ty, None, self.drop_plans) {
                        self.line(format!(
                            "movq {}, %rax",
                            field(self.value_storage(*value)?, index)
                        ));
                        self.line(format!(
                            "movq %rax, {}",
                            field(self.frame.local(*local)?, index)
                        ));
                    }
                    return Ok(());
                }
                if is_supported_map_type(&local_ty) {
                    let destination = self.frame.local(*local)?;
                    if self.map_storage(*value)? == destination {
                        return Ok(());
                    }
                    self.emit_owned_expression(*value, pending_moves)?;
                    let source = self.value_storage(*value)?;
                    if *replaces_owner {
                        self.emit_map_drop(destination, &local_ty, block, instruction_index, true);
                    } else {
                        self.line(format!("cmpq $0, {}", field(destination, MAP_I64_ACTIVE)));
                        self.line("jne .Lvega_string_invalid_owner");
                    }
                    self.move_map_record(source, destination);
                    return Ok(());
                }
                if is_supported_list_type(&local_ty) {
                    let destination = self.frame.local(*local)?;
                    let source = self.list_storage(*value)?;
                    if source == destination {
                        return Ok(());
                    }
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_list_drop(destination, &local_ty, block, instruction_index, true);
                    } else {
                        self.line(format!("cmpq $0, {}", field(destination, LIST_I64_ACTIVE)));
                        self.line("jne .Lvega_string_invalid_owner");
                    }
                    self.move_list_record(source, destination);
                    return Ok(());
                }
                if is_supported_option_type(&local_ty) {
                    let destination = self.frame.local(*local)?;
                    let source = self.value_storage(*value)?;
                    if source == destination {
                        return Ok(());
                    }
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_option_drop(
                            destination,
                            &local_ty,
                            block,
                            instruction_index,
                            true,
                        )?;
                    }
                    for index in 0..frame_width(&local_ty, None, self.drop_plans) {
                        self.line(format!("movq {}, %rax", field(source, index)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        self.line(format!("movq $0, {}", field(source, index)));
                    }
                    return Ok(());
                }
                if is_supported_result_type(&local_ty, self.drop_plans) {
                    let destination = self.frame.local(*local)?;
                    let source = self.value_storage(*value)?;
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_result_drop(
                            destination,
                            &local_ty,
                            block,
                            instruction_index,
                            true,
                        )?;
                    }
                    let width = frame_width(&local_ty, None, self.drop_plans);
                    for index in 0..width {
                        self.line(format!("movq {}, %rax", field(source, index)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        self.line(format!("movq $0, {}", field(source, index)));
                    }
                    self.line(format!("movq $2, {}", field(source, 0)));
                    return Ok(());
                }
                if is_supported_struct_type(&local_ty, self.drop_plans) {
                    let destination = self.frame.local(*local)?;
                    let source = self.value_storage(*value)?;
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        let layout = layout_type(&local_ty)
                            .ok_or_else(|| fail(self.function, "Struct assignment sin layout"))?;
                        self.emit_struct_drop_layout(
                            destination,
                            &layout,
                            block,
                            instruction_index,
                            true,
                        )?;
                    }
                    self.emit_move_aggregate(source, destination, &local_ty)?;
                    return Ok(());
                }
                self.emit_owned_expression(*value, pending_moves)?;
                let destination = self.frame.local(*local)?;
                if *replaces_owner {
                    self.emit_drop(destination, block, instruction_index, true);
                } else {
                    self.line(format!("cmpq $0, {}", field(destination, STRING_ACTIVE)));
                    self.line("jne .Lvega_string_invalid_owner");
                }
                let source = self.value_storage(*value)?;
                self.move_record(source, destination);
            }
            _ => {
                return Err(fail(
                    self.function,
                    "instruction dispatch inconsistente para owner ASM",
                ))
            }
        }
        Ok(())
    }

    pub(super) fn returns_from_local(&self, value: ValueId, local: LocalId) -> bool {
        if self.value_slots.get(&value) == Some(&local) {
            return true;
        }
        self.expression(value).is_ok_and(|expression| {
            matches!(expression.kind, crate::resource_ir::ResourceValueOperation::Local(source) if source == local)
        })
    }
}
