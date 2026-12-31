use super::imports::{
    fail, field, is_supported_option_type, is_supported_result_type, option_payload_type,
    record_words, result_payload_words, result_types, BTreeSet, FunctionEmitter, LocalId,
    OwnershipTerminator,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_try_terminator(
        &mut self,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        match terminator {
            OwnershipTerminator::Try {
                operand,
                result: try_value,
                success,
                error,
                error_conversion,
            } => {
                let operand_ty = self.expression(*operand)?.ty.clone();
                if let Some(payload_ty) = option_payload_type(&operand_ty)
                    .filter(|_| is_supported_option_type(&operand_ty))
                {
                    let return_payload = option_payload_type(&self.resources.return_type)
                        .filter(|_| is_supported_option_type(&self.resources.return_type))
                        .ok_or_else(|| {
                            fail(self.function, "? de Option requiere retorno Option")
                        })?;
                    if payload_ty != return_payload
                        || self.expression(*try_value)?.ty != *payload_ty
                    {
                        return Err(fail(
                            self.function,
                            "? de Option requiere payload y retorno compatibles",
                        ));
                    }
                    self.emit_owned_expression(*operand, pending_moves)?;
                    let source = self.value_storage(*operand)?;
                    let success_label = self.fresh_label("try_option_some");
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line(format!("je {success_label}"));
                    self.line(format!("cmpq $0, {}", field(source, 0)));
                    self.line("jne .Lvega_string_invalid_owner");
                    self.line(format!("jmp {}", self.block_label(*error)));
                    self.label(success_label);
                    let payload_width = record_words(payload_ty, self.drop_plans)
                        .ok_or_else(|| fail(self.function, "payload Option sin layout"))?;
                    let destination = self.value_storage(*try_value)?;
                    for index in 0..payload_width {
                        self.line(format!("movq {}, %rax", field(source + 8, index)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        self.line(format!("movq $0, {}", field(source + 8, index)));
                    }
                    self.line(format!("movq $0, {}", field(source, 0)));
                    self.emitted.insert(*try_value);
                    self.line(format!("jmp {}", self.block_label(*success)));
                    return Ok(());
                }
                let (ok_ty, err_ty) = result_types(&operand_ty)
                    .filter(|_| is_supported_result_type(&operand_ty, self.drop_plans))
                    .ok_or_else(|| fail(self.function, "? requiere Result con layout/Drop ASM"))?;
                let (_, return_err) = result_types(&self.resources.return_type)
                    .filter(|_| {
                        is_supported_result_type(&self.resources.return_type, self.drop_plans)
                    })
                    .ok_or_else(|| fail(self.function, "la función con ? debe retornar Result"))?;
                let conversion = error_conversion.as_ref().filter(|conversion| {
                    conversion.source == *err_ty && conversion.destination == *return_err
                });
                if err_ty != return_err && conversion.is_none() {
                    return Err(fail(
                        self.function,
                        "? requiere un From resuelto y verificado en el IR",
                    ));
                }
                if self.expression(*try_value)?.ty != *ok_ty {
                    return Err(fail(
                        self.function,
                        "payload Ok de ? no coincide con el retorno",
                    ));
                }
                self.emit_owned_expression(*operand, pending_moves)?;
                let source = self.value_storage(*operand)?;
                let success_label = self.fresh_label("try_ok");
                self.line(format!("cmpq $1, {}", field(source, 0)));
                self.line(format!("je {success_label}"));
                self.line(format!("cmpq $0, {}", field(source, 0)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("jmp {}", self.block_label(*error)));
                self.label(success_label);
                let payload_width = result_payload_words(ok_ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Ok sin layout ASM"))?;
                let destination = self.value_storage(*try_value)?;
                for index in 0..payload_width {
                    self.line(format!("movq {}, %rax", field(source + 8, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source + 8, index)));
                }
                self.line(format!("movq $2, {}", field(source, 0)));
                self.emitted.insert(*try_value);
                self.line(format!("jmp {}", self.block_label(*success)));
            }
            _ => {
                return Err(fail(
                    self.function,
                    "terminator dispatch inconsistente para Try ASM",
                ))
            }
        }
        Ok(())
    }
}
