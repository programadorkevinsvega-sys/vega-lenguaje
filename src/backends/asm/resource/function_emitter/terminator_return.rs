use super::imports::{
    fail, field, frame_width, is_supported_list_type, is_supported_map_type,
    is_supported_option_type, is_supported_result_type, is_supported_struct_type, BTreeSet,
    FunctionEmitter, LocalId, OwnershipTerminator, Type,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_return_terminator(
        &mut self,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        match terminator {
            OwnershipTerminator::Return(value) => {
                if let Some(value) = value {
                    match &self.resources.return_type {
                        Type::String => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .string_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret"))?,
                            );
                        }
                        ty if is_supported_map_type(ty) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_map_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame.map_return_pointer.ok_or_else(|| {
                                    fail(self.function, "falta slot de retorno Map")
                                })?,
                            );
                        }
                        ty if is_supported_list_type(ty) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_list_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame.list_return_pointer.ok_or_else(|| {
                                    fail(self.function, "falta slot de retorno List")
                                })?,
                            );
                        }
                        ty if is_supported_option_type(ty) => {
                            self.emit_expression(*value, pending_moves)?;
                            let source = self.value_storage(*value)?;
                            let return_slot = self
                                .frame
                                .option_return_pointer
                                .ok_or_else(|| fail(self.function, "falta slot sret Option"))?;
                            self.line(format!("movq {}, %r10", field(return_slot, 0)));
                            self.line("testq %r10, %r10");
                            self.line("je .Lvega_string_invalid_owner");
                            for index in 0..frame_width(ty, None, self.drop_plans) {
                                self.line(format!("movq {}, %rax", field(source, index)));
                                self.line(format!("movq %rax, {}(%r10)", index * 8));
                                self.line(format!("movq $0, {}", field(source, index)));
                            }
                        }
                        ty if is_supported_struct_type(ty, self.drop_plans) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_aggregate_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .struct_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret Struct"))?,
                                ty,
                            )?;
                        }
                        ty if is_supported_result_type(ty, self.drop_plans) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_result_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .result_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret Result"))?,
                                ty,
                            )?;
                        }
                        Type::I64 | Type::Bool => {
                            self.emit_expression(*value, pending_moves)?;
                            self.line(format!(
                                "movq {}, %rax",
                                field(self.value_storage(*value)?, 0)
                            ));
                        }
                        _ => {
                            return Err(fail(
                                self.function,
                                "tipo de retorno no soportado por ASM String",
                            ))
                        }
                    }
                } else {
                    self.line("xorl %eax, %eax");
                }
                if self.resources.name == "main"
                    && self.module.iter().any(|function| {
                        function.locals.iter().any(|local| {
                            is_supported_map_type(&local.1) || is_supported_list_type(&local.1)
                        }) || function.values.iter().any(|expression| {
                            is_supported_map_type(&expression.ty)
                                || is_supported_list_type(&expression.ty)
                        })
                    })
                {
                    self.line("call lg_map_i64_verify_ids");
                }
                self.line(format!("jmp .Lvega_{}_return", self.function_index));
            }
            _ => {
                return Err(fail(
                    self.function,
                    "terminator dispatch inconsistente para Return ASM",
                ))
            }
        }
        Ok(())
    }
}
