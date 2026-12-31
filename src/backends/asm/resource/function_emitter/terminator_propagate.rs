use super::imports::{
    fail, field, frame_width, is_error_type, is_supported_list_type, is_supported_map_type,
    is_supported_option_type, is_supported_result_type, is_supported_struct_type,
    option_payload_type, result_payload_words, result_types, FunctionEmitter, OwnershipTerminator,
    ParamMode, Type, STRING_LEN, STRING_PTR,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_propagate_terminator(
        &mut self,
        terminator: &OwnershipTerminator,
    ) -> Result<(), String> {
        match terminator {
            OwnershipTerminator::Propagate {
                operand,
                result: _,
                error_conversion,
            } => {
                let operand_ty = self.expression(*operand)?.ty.clone();
                if let Some(payload_ty) = option_payload_type(&operand_ty)
                    .filter(|_| is_supported_option_type(&operand_ty))
                {
                    if option_payload_type(&self.resources.return_type)
                        .filter(|_| is_supported_option_type(&self.resources.return_type))
                        != Some(payload_ty)
                        || error_conversion.is_some()
                    {
                        return Err(fail(
                            self.function,
                            "propagación de Option requiere retorno Option del mismo payload",
                        ));
                    }
                    let return_slot = self
                        .frame
                        .option_return_pointer
                        .ok_or_else(|| fail(self.function, "falta slot sret Option"))?;
                    let width = frame_width(&self.resources.return_type, None, self.drop_plans);
                    self.line(format!("movq {}, %r10", field(return_slot, 0)));
                    self.line("testq %r10, %r10");
                    self.line("je .Lvega_string_invalid_owner");
                    for index in 0..width {
                        self.line(format!("movq $0, {}(%r10)", index * 8));
                    }
                    self.line(format!("jmp .Lvega_{}_return", self.function_index));
                    return Ok(());
                }
                let (_, err_ty) = result_types(&operand_ty)
                    .filter(|_| is_supported_result_type(&operand_ty, self.drop_plans))
                    .ok_or_else(|| fail(self.function, "propagación requiere Result"))?;
                let (_, return_err) = result_types(&self.resources.return_type)
                    .filter(|_| {
                        is_supported_result_type(&self.resources.return_type, self.drop_plans)
                    })
                    .ok_or_else(|| fail(self.function, "la función debe retornar Result"))?;
                let conversion = error_conversion.as_ref().filter(|conversion| {
                    conversion.source == *err_ty && conversion.destination == *return_err
                });
                if err_ty != return_err && conversion.is_none() {
                    return Err(fail(
                        self.function,
                        "propagación Result requiere un From resuelto y verificado",
                    ));
                }
                let source = self.value_storage(*operand)?;
                let return_slot = self
                    .frame
                    .result_return_pointer
                    .ok_or_else(|| fail(self.function, "falta slot sret para propagación"))?;
                let error_payload_width = result_payload_words(err_ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Err sin layout ASM"))?;
                let return_width = frame_width(&self.resources.return_type, None, self.drop_plans);
                let is_error = self.fresh_label("try_propagate_error");
                self.line(format!("cmpq $0, {}", field(source, 0)));
                self.line(format!("je {is_error}"));
                self.line("jmp .Lvega_string_invalid_owner");
                self.label(is_error);
                self.line(format!("movq {}, %r10", field(return_slot, 0)));
                self.line("testq %r10, %r10");
                self.line("je .Lvega_string_invalid_owner");
                if let Some(conversion) = conversion {
                    let destination_width = frame_width(return_err, None, self.drop_plans);
                    if destination_width > return_width.saturating_sub(1) {
                        return Err(fail(
                            self.function,
                            "payload convertido excede layout Result",
                        ));
                    }
                    self.line("movq $0, (%r10)");
                    self.line("leaq 8(%r10), %rdi");
                    let payload = source + 8;
                    let target_register = &crate::asm_codegen::ARG_REGS[1];
                    if *err_ty == Type::String && conversion.parameter_mode == ParamMode::Read {
                        self.line(format!("movq {}, %rsi", field(payload, STRING_PTR)));
                        self.line(format!("movq {}, %rdx", field(payload, STRING_LEN)));
                    } else if is_supported_struct_type(err_ty, self.drop_plans)
                        || *err_ty == Type::String
                        || is_error_type(err_ty)
                        || is_supported_map_type(err_ty)
                        || is_supported_list_type(err_ty)
                    {
                        self.line(format!("leaq {}(%rbp), {}", payload, target_register));
                    } else if error_payload_width == 1
                        && conversion.parameter_mode == ParamMode::Read
                    {
                        self.line(format!("movq {}, {}", field(payload, 0), target_register));
                    } else {
                        return Err(fail(
                            self.function,
                            "From ASM requiere payload propietario con ABI verificado",
                        ));
                    }
                    let target = self
                        .symbols
                        .get(&conversion.function)
                        .ok_or_else(|| fail(self.function, "símbolo ASM ausente para From"))?;
                    self.line(format!("call {target}"));
                    if conversion.parameter_mode == ParamMode::Own {
                        for index in 0..error_payload_width {
                            self.line(format!("movq $0, {}", field(payload, index)));
                        }
                        self.line(format!("movq $2, {}", field(source, 0)));
                    } else {
                        self.emit_result_drop(source, &operand_ty, 0, 0, true)?;
                    }
                } else {
                    self.line("movq $0, (%r10)");
                    for index in 0..return_width.saturating_sub(1).min(error_payload_width) {
                        self.line(format!("movq {}, %rax", field(source + 8, index)));
                        self.line(format!("movq %rax, {}(%r10)", 8 + index * 8));
                        self.line(format!("movq $0, {}", field(source + 8, index)));
                    }
                    self.line(format!("movq $2, {}", field(source, 0)));
                }
                self.line(format!("jmp .Lvega_{}_return", self.function_index));
            }
            _ => {
                return Err(fail(
                    self.function,
                    "terminator dispatch inconsistente para Propagate ASM",
                ))
            }
        }
        Ok(())
    }
}
