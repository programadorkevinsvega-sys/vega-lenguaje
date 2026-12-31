use super::imports::{
    fail, field, is_supported_list_type, is_supported_map_type, is_supported_option_type,
    is_supported_result_type, is_supported_struct_type, FunctionEmitter, ParamMode,
    ResourceSsaFunction, Type, ValueId, STRING_LEN, STRING_PTR,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn prepare_call_arguments(
        &mut self,
        call: ValueId,
        expression: &crate::resource_ir::ResourceValue,
        name: &str,
        callee_function: &ResourceSsaFunction,
        arguments: &[ValueId],
    ) -> Result<(), String> {
        let mut register = 0usize;
        if callee_function.return_type == Type::String {
            if expression.ty != Type::String {
                return Err(fail(self.function, "tipo de retorno String incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_map_type(&callee_function.return_type) {
            if !is_supported_map_type(&expression.ty) {
                return Err(fail(self.function, "tipo de retorno Map incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_list_type(&callee_function.return_type) {
            if !is_supported_list_type(&expression.ty) {
                return Err(fail(self.function, "tipo de retorno List incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_option_type(&callee_function.return_type) {
            if !is_supported_option_type(&expression.ty)
                || callee_function.return_type != expression.ty
            {
                return Err(fail(self.function, "tipo de retorno Option incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_struct_type(&callee_function.return_type, self.drop_plans) {
            if !is_supported_struct_type(&expression.ty, self.drop_plans) {
                return Err(fail(self.function, "tipo de retorno Struct incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_result_type(&callee_function.return_type, self.drop_plans) {
            if !is_supported_result_type(&expression.ty, self.drop_plans) {
                return Err(fail(self.function, "tipo de retorno Result incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        }
        for (index, (argument, parameter)) in
            arguments.iter().zip(&callee_function.params).enumerate()
        {
            let local = callee_function
                .locals
                .get(parameter.local.0 as usize)
                .filter(|local| local.0 == parameter.local)
                .ok_or_else(|| {
                    fail(
                        self.function,
                        format!(
                            "parámetro LocalId {} inexistente en {name}",
                            parameter.local.0
                        ),
                    )
                })?;
            let argument_type = &self.expression(*argument)?.ty;
            if *argument_type != local.1 {
                return Err(fail(
                    self.function,
                    format!(
                        "argumento {} {:?} incompatible con parámetro LocalId {} {:?} en llamada a {name}",
                        index,
                        argument_type,
                        parameter.local.0,
                        local.1
                    ),
                ));
            }
            if local.1 == Type::String {
                match parameter.mode {
                    ParamMode::Read => {
                        if register + 1 >= 6 {
                            return Err(fail(self.function, "llamada excede registros ABI"));
                        }
                        let source = self.value_storage(*argument)?;
                        self.line(format!(
                            "movq {}, {}",
                            field(source, STRING_PTR),
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        self.line(format!(
                            "movq {}, {}",
                            field(source, STRING_LEN),
                            crate::asm_codegen::ARG_REGS[register + 1]
                        ));
                        register += 2;
                    }
                    ParamMode::Own => {
                        if register >= 6
                            || self.expression(*argument)?.access
                                != crate::resource_ir::ResourceAccess::Own
                        {
                            return Err(fail(
                                self.function,
                                "argumento String own no tiene transferencia verificada",
                            ));
                        }
                        self.line(format!(
                            "leaq {}(%rbp), {}",
                            self.value_storage(*argument)?,
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        register += 1;
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro String mut no soportado"))
                    }
                }
            } else if is_supported_map_type(&local.1) {
                if register >= 6 || self.expression(*argument)?.ty != local.1 {
                    return Err(fail(
                        self.function,
                        "argumento Map incompatible o ABI excedido",
                    ));
                }
                if parameter.mode == ParamMode::Own
                    && self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                {
                    return Err(fail(
                        self.function,
                        "argumento Map own no tiene transferencia verificada",
                    ));
                }
                let source = if parameter.mode == ParamMode::Own {
                    self.value_storage(*argument)?
                } else {
                    self.map_storage(*argument)?
                };
                self.line(format!(
                    "leaq {}(%rbp), {}",
                    source,
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            } else if is_supported_list_type(&local.1) {
                if register >= 6 || self.expression(*argument)?.ty != local.1 {
                    return Err(fail(
                        self.function,
                        "argumento List incompatible o ABI excedido",
                    ));
                }
                if parameter.mode == ParamMode::Own
                    && self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                {
                    return Err(fail(
                        self.function,
                        "argumento List own no tiene transferencia verificada",
                    ));
                }
                if parameter.mode == ParamMode::Mut {
                    return Err(fail(self.function, "parámetro List mut no soportado"));
                }
                let source = if parameter.mode == ParamMode::Own {
                    self.value_storage(*argument)?
                } else {
                    self.list_storage(*argument)?
                };
                self.line(format!(
                    "leaq {}(%rbp), {}",
                    source,
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            } else if is_supported_struct_type(&local.1, self.drop_plans) {
                if register >= 6 {
                    return Err(fail(
                        self.function,
                        "argumento Struct excede los registros ABI",
                    ));
                }
                if parameter.mode == ParamMode::Own {
                    if self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                    {
                        return Err(fail(
                            self.function,
                            "argumento Struct own no tiene transferencia verificada",
                        ));
                    }
                    self.line(format!(
                        "leaq {}(%rbp), {}",
                        self.value_storage(*argument)?,
                        crate::asm_codegen::ARG_REGS[register]
                    ));
                } else if parameter.mode == ParamMode::Read {
                    let source = match self.expression(*argument)?.kind {
                        crate::resource_ir::ResourceValueOperation::Local(local) => {
                            self.frame.local(local)?
                        }
                        crate::resource_ir::ResourceValueOperation::Field { .. } => {
                            let (local, offset, field_ty) = self.local_field_location(*argument)?;
                            if field_ty != self.expression(*argument)?.ty {
                                return Err(fail(
                                    self.function,
                                    "lectura Struct de campo con tipo/layout incoherente",
                                ));
                            }
                            self.frame.local(local)? + offset
                        }
                        _ => {
                            return Err(fail(
                                self.function,
                                "Struct read debe provenir de un lugar verificado",
                            ))
                        }
                    };
                    self.line(format!(
                        "leaq {}(%rbp), {}",
                        source,
                        crate::asm_codegen::ARG_REGS[register]
                    ));
                } else {
                    return Err(fail(self.function, "parámetro Struct mut no soportado"));
                }
                register += 1;
            } else if is_supported_result_type(&local.1, self.drop_plans) {
                if parameter.mode != ParamMode::Own
                    || register >= 6
                    || self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                {
                    return Err(fail(
                        self.function,
                        "argumento Result requiere transferencia own verificada",
                    ));
                }
                self.line(format!(
                    "leaq {}(%rbp), {}",
                    self.value_storage(*argument)?,
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            } else {
                if register >= 6 {
                    return Err(fail(self.function, "llamada excede registros ABI"));
                }
                self.line(format!(
                    "movq {}, {}",
                    field(self.value_storage(*argument)?, 0),
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            }
        }
        Ok(())
    }
}
