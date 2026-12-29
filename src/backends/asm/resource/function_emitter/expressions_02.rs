impl<'a> FunctionEmitter<'a> {
    fn emit_owned_expression(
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

    fn emit_concat(
        &mut self,
        value: ValueId,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let owner = self
            .resources
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| fail(self.function, "concatenación sin OwnerId verificado"))?;
        let left_slot = self.value_storage(left)?;
        let right_slot = self.value_storage(right)?;
        self.line(format!("movq {}, %rax", field(left_slot, STRING_LEN)));
        self.line(format!("addq {}, %rax", field(right_slot, STRING_LEN)));
        self.line("jo .Lvega_integer_overflow");
        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
        self.line("addq $1, %rax");
        self.line("jo .Lvega_string_overflow");
        self.line("movq %rax, %rdi");
        self.line("call malloc@PLT");
        self.line("testq %rax, %rax");
        self.line("je .Lvega_string_alloc_failure");
        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
        self.line(format!("movq $1, {}", field(destination, STRING_HEAP)));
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
        let left_done = self.fresh_label("concat_left_done");
        self.line(format!("cmpq $0, {}", field(left_slot, STRING_LEN)));
        self.line(format!("je {left_done}"));
        self.line(format!("movq {}, %rdi", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rsi", field(left_slot, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(left_slot, STRING_LEN)));
        self.line("call memcpy@PLT");
        self.label(left_done);
        let right_done = self.fresh_label("concat_right_done");
        self.line(format!("cmpq $0, {}", field(right_slot, STRING_LEN)));
        self.line(format!("je {right_done}"));
        self.line(format!("movq {}, %rdi", field(destination, STRING_PTR)));
        self.line(format!("addq {}, %rdi", field(left_slot, STRING_LEN)));
        self.line(format!("movq {}, %rsi", field(right_slot, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(right_slot, STRING_LEN)));
        self.line("call memcpy@PLT");
        self.label(right_done);
        self.line(format!("movq {}, %rax", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rcx", field(destination, STRING_LEN)));
        self.line("movb $0, (%rax,%rcx)");
        self.line(format!("movq $1, {}", field(destination, STRING_ACTIVE)));
        Ok(())
    }

    fn emit_error_value(
        &mut self,
        call: ValueId,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        if arguments.len() != 1
            || !is_error_type(&self.expression(call)?.ty)
            || self.expression(arguments[0])?.ty != Type::String
        {
            return Err(fail(self.function, "error requiere String y produce Error"));
        }
        let owner = self.owner_for(call)?;
        self.emit_expression(arguments[0], pending_moves)?;
        let source = self.value_storage(arguments[0])?;
        let destination = self.value_storage(call)?;
        self.line(format!("movq {}, %rcx", field(source, STRING_LEN)));
        self.line(format!("movq %rcx, {}", field(destination, STRING_LEN)));
        self.line("testq %rcx, %rcx");
        let copy_done = self.fresh_label("error_empty_copy");
        self.line(format!("je {copy_done}"));
        self.line("movq %rcx, %rdi");
        self.line("addq $1, %rdi");
        self.line("jo .Lvega_string_overflow");
        self.line("call malloc@PLT");
        self.line("testq %rax, %rax");
        self.line("je .Lvega_string_alloc_failure");
        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
        self.line(format!("movq $1, {}", field(destination, STRING_HEAP)));
        self.line(format!("movq {}, %rdx", field(source, STRING_LEN)));
        self.line(format!("movq {}, %rsi", field(source, STRING_PTR)));
        self.line("movq %rax, %rdi");
        self.line("call memcpy@PLT");
        self.line(format!("movq {}, %rax", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rcx", field(destination, STRING_LEN)));
        self.line("movb $0, (%rax,%rcx)");
        self.label(copy_done);
        self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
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
        self.emitted.insert(call);
        Ok(())
    }

}
