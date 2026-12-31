use super::imports::{
    fail, field, is_supported_list_type, is_supported_map_type, is_supported_option_type,
    is_supported_result_type, is_supported_struct_type, BTreeSet, FunctionEmitter, LocalId,
    ParamMode, Type, ValueId,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_vega_call(
        &mut self,
        call: ValueId,
        expression: &crate::resource_ir::ResourceValue,
        name: String,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let callee_function = self
            .module
            .iter()
            .find(|candidate| candidate.name == name)
            .ok_or_else(|| {
                fail(
                    self.function,
                    format!("llamada externa no soportada: {name}"),
                )
            })?;
        if arguments.len() != callee_function.params.len() {
            return Err(fail(
                self.function,
                format!("aridad incompatible para {name}"),
            ));
        }
        for (argument, parameter) in arguments.iter().zip(&callee_function.params) {
            if parameter.mode == ParamMode::Own {
                self.emit_owned_expression(*argument, pending_moves)?;
            } else if parameter.mode == ParamMode::Read
                && is_supported_struct_type(&self.expression(*argument)?.ty, self.drop_plans)
            {
                // Struct read is passed by address below; materializing an
                // aggregate copy here would incorrectly imply ownership.
            } else if is_supported_map_type(&self.expression(*argument)?.ty) {
                self.map_storage(*argument)?;
            } else if is_supported_list_type(&self.expression(*argument)?.ty) {
                self.list_storage(*argument)?;
            } else {
                self.emit_expression(*argument, pending_moves)?;
            }
        }
        self.prepare_call_arguments(call, expression, &name, callee_function, arguments)?;
        let target = self
            .symbols
            .get(&name)
            .ok_or_else(|| fail(self.function, format!("símbolo ausente para {name}")))?;
        self.line(format!("call {target}"));
        if expression.ty == Type::String {
            if callee_function.return_type != Type::String {
                return Err(fail(self.function, "retorno String incompatible"));
            }
        } else if is_supported_map_type(&expression.ty) {
            if !is_supported_map_type(&callee_function.return_type) {
                return Err(fail(self.function, "retorno Map incompatible"));
            }
        } else if is_supported_list_type(&expression.ty) {
            if !is_supported_list_type(&callee_function.return_type) {
                return Err(fail(self.function, "retorno List incompatible"));
            }
        } else if is_supported_option_type(&expression.ty) {
            if !is_supported_option_type(&callee_function.return_type)
                || callee_function.return_type != expression.ty
            {
                return Err(fail(self.function, "retorno Option incompatible"));
            }
        } else if is_supported_struct_type(&expression.ty, self.drop_plans) {
            if !is_supported_struct_type(&callee_function.return_type, self.drop_plans) {
                return Err(fail(self.function, "retorno Struct incompatible"));
            }
        } else if is_supported_result_type(&expression.ty, self.drop_plans) {
            if !is_supported_result_type(&callee_function.return_type, self.drop_plans) {
                return Err(fail(self.function, "retorno Result incompatible"));
            }
        } else if expression.ty != Type::Unit {
            self.line(format!(
                "movq %rax, {}",
                field(self.value_storage(call)?, 0)
            ));
        }
        Ok(())
    }
}
