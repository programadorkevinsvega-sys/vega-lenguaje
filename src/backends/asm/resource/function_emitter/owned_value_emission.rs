use super::imports::{
    fail, field, frame_width, is_error_type, is_supported_list_type, is_supported_map_type,
    is_supported_option_type, is_supported_result_type, is_supported_struct_type, BTreeSet,
    FunctionEmitter, LocalId, ParamMode, Type, ValueId,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_owned_expression(
        &mut self,
        id: ValueId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let expression = self.expression(id)?.clone();
        if is_supported_struct_type(&expression.ty, self.drop_plans) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un Struct read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                self.emit_move_aggregate(source, destination, &expression.ty)?;
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if matches!(
            expression.kind,
            crate::resource_ir::ResourceValueOperation::Field { .. }
        ) && (expression.ty == Type::String
            || is_supported_struct_type(&expression.ty, self.drop_plans))
        {
            let (local, offset, field_ty) = self.local_field_location(id)?;
            let source = self.frame.local(local)? + offset;
            let destination = self.value_storage(id)?;
            if field_ty == Type::String {
                self.move_record(source, destination);
            } else {
                self.emit_move_aggregate(source, destination, &field_ty)?;
            }
            self.emitted.insert(id);
            return Ok(());
        }
        if is_supported_map_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                self.move_map_record(source, destination);
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_supported_list_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                self.move_list_record(source, destination);
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_supported_option_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                for index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq {}, %rax", field(source, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source, index)));
                }
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_supported_result_type(&expression.ty, self.drop_plans) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                if source == destination {
                    pending_moves.remove(&local);
                    self.emitted.insert(id);
                    return Ok(());
                }
                let width = frame_width(&expression.ty, None, self.drop_plans);
                for index in 0..width {
                    self.line(format!("movq {}, %rax", field(source, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source, index)));
                }
                self.line(format!("movq $2, {}", field(source, 0)));
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_error_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un Error read"));
                }
                self.move_record(self.frame.local(local)?, self.value_storage(id)?);
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if expression.ty != Type::String {
            return self.emit_expression(id, pending_moves);
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
            let local_info = self.local_type(local)?;
            if local_info.2 == Some(ParamMode::Read) {
                return Err(fail(self.function, "no se puede mover un parámetro read"));
            }
            let source = self.frame.local(local)?;
            let destination = self.value_storage(id)?;
            self.move_record(source, destination);
            pending_moves.remove(&local);
            self.emitted.insert(id);
            return Ok(());
        }
        self.emit_expression(id, pending_moves)
    }
}
