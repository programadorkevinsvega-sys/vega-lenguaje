impl<'a> FunctionEmitter<'a> {
    fn emit_expression(
        &mut self,
        id: ValueId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        if !self.emitted.insert(id) {
            return Ok(());
        }
        let expression = self.expression(id)?.clone();
        let destination = self.value_storage(id)?;
        match expression.kind {
            crate::resource_ir::ResourceValueOperation::String(_) => {
                if !self.allocated_literals.contains(&id) {
                    return Err(fail(
                        self.function,
                        format!("String ValueId {} carece de AllocateString", id.0),
                    ));
                }
            }
            crate::resource_ir::ResourceValueOperation::Map(_) => {
                if !self.allocated_maps.contains(&id) {
                    return Err(fail(
                        self.function,
                        format!("Map ValueId {} carece de Allocate verificado", id.0),
                    ));
                }
            }
            crate::resource_ir::ResourceValueOperation::F64Bits(_) => {
                return Err(fail(self.function, "Float no tiene lowering ASM String"));
            }
            crate::resource_ir::ResourceValueOperation::Bool(value) => {
                self.line(format!("movq ${}, %rax", i32::from(value)));
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::I64(value) => {
                self.line(format!("movabsq ${value}, %rax"));
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::Local(local) => {
                let source = self.frame.local(local)?;
                match expression.ty {
                    Type::String => {
                        self.line(format!("movq {}, %rax", field(source, STRING_PTR)));
                        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
                        self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
                        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
                    }
                    Type::I64 | Type::Bool => {
                        self.line(format!("movq {}, %rax", field(source, 0)));
                        self.line(format!("movq %rax, {}", field(destination, 0)));
                    }
                    ty if is_supported_option_type(&ty) => {
                        for index in 0..frame_width(&ty, None, self.drop_plans) {
                            self.line(format!("movq {}, %rax", field(source, index)));
                            self.line(format!("movq %rax, {}", field(destination, index)));
                        }
                    }
                    ty if is_supported_result_type(&ty, self.drop_plans) => {
                        for index in 0..frame_width(&ty, None, self.drop_plans) {
                            self.line(format!("movq {}, %rax", field(source, index)));
                            self.line(format!("movq %rax, {}", field(destination, index)));
                        }
                    }
                    _ => return Err(fail(self.function, "lectura local no soportada")),
                }
            }
            crate::resource_ir::ResourceValueOperation::Unary { op, operand } => {
                self.emit_expression(operand, pending_moves)?;
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(operand)?, 0)
                ));
                match op {
                    crate::verified_ir::UnaryOp::Not => {
                        self.line("testq %rax, %rax");
                        self.line("sete %al");
                        self.line("movzbq %al, %rax");
                    }
                    crate::verified_ir::UnaryOp::Negate => {
                        self.line("negq %rax");
                        self.line("jo .Lvega_integer_overflow");
                    }
                }
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::Binary { op, left, right } => {
                let left_type = self.expression(left)?.ty.clone();
                let right_type = self.expression(right)?.ty.clone();
                if expression.ty == Type::String
                    && left_type == Type::String
                    && right_type == Type::String
                    && op == FrontendBinaryOp::Add
                {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_concat(id, left, right, destination)?;
                } else if left_type == Type::String
                    && right_type == Type::String
                    && matches!(op, FrontendBinaryOp::Eq | FrontendBinaryOp::Ne)
                {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_string_comparison(op, left, right, destination)?;
                } else if matches!(op, FrontendBinaryOp::And | FrontendBinaryOp::Or) {
                    self.emit_boolean_binary(op, left, right, destination, pending_moves)?;
                } else {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_scalar_binary(op, left, right, destination)?;
                }
            }
            crate::resource_ir::ResourceValueOperation::Call {
                callee, arguments, ..
            } => self.emit_call(id, callee, &arguments, pending_moves)?,
            crate::resource_ir::ResourceValueOperation::Index { base, index } => {
                if !is_list_i64(&self.expression(base)?.ty)
                    || self.expression(index)?.ty != Type::I64
                    || expression.ty != Type::I64
                {
                    return Err(fail(
                        self.function,
                        "indexación auxiliar de Map requiere List[Int][Int]",
                    ));
                }
                self.emit_expression(index, pending_moves)?;
                self.line(format!("leaq {}(%rbp), %rdi", self.list_storage(base)?));
                self.line(format!(
                    "movq {}, %rsi",
                    field(self.value_storage(index)?, 0)
                ));
                self.line("call lg_list_i64_at");
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::Field { .. } => {
                let (local, offset, field_ty) = self.local_field_location(id)?;
                let source = self.frame.local(local)? + offset;
                if expression.access == crate::resource_ir::ResourceAccess::Own {
                    let destination = self.value_storage(id)?;
                    if field_ty == Type::String {
                        self.move_record(source, destination);
                    } else if is_supported_struct_type(&field_ty, self.drop_plans) {
                        self.emit_move_aggregate(source, destination, &field_ty)?;
                    } else {
                        return Err(fail(
                            self.function,
                            format!("movimiento de campo Struct ASM no soportado: {field_ty:?}"),
                        ));
                    }
                    self.emitted.insert(id);
                    return Ok(());
                }
                match field_ty {
                    Type::String
                        if expression.access == crate::resource_ir::ResourceAccess::Read =>
                    {
                        for index in [STRING_PTR, STRING_LEN] {
                            self.line(format!("movq {}, %rax", field(source, index)));
                            self.line(format!("movq %rax, {}", field(destination, index)));
                        }
                    }
                    Type::I64 | Type::Bool => {
                        self.line(format!("movq {}, %rax", field(source, 0)));
                        self.line(format!("movq %rax, {}", field(destination, 0)));
                    }
                    other => {
                        return Err(fail(
                            self.function,
                            format!("lectura de campo Struct ASM no soportada: {other:?}"),
                        ));
                    }
                }
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name)
                if name == "None" && is_supported_option_type(&expression.ty) =>
            {
                for index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(destination, index)));
                }
            }
            crate::resource_ir::ResourceValueOperation::Symbol(_)
            | crate::resource_ir::ResourceValueOperation::Try(_)
            | crate::resource_ir::ResourceValueOperation::Await(_)
            | crate::resource_ir::ResourceValueOperation::Lambda { .. } => {
                return Err(fail(
                    self.function,
                    format!("expresión ASM String no soportada: {:?}", expression.kind),
                ))
            }
            crate::resource_ir::ResourceValueOperation::List(_) => {
                if !is_supported_list_type(&expression.ty) || !self.allocated_lists.contains(&id) {
                    return Err(fail(
                        self.function,
                        "literal List sin Allocate verificado en Resource SSA",
                    ));
                }
                self.emitted.insert(id);
            }
        }
        Ok(())
    }

}
