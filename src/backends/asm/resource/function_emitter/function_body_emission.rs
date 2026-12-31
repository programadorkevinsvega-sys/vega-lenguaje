use super::imports::{
    fail, field, frame_width, is_supported_list_type, is_supported_map_type,
    is_supported_option_type, is_supported_result_type, is_supported_struct_type, BTreeSet,
    FunctionEmitter, ParamMode, Type, STRING_LEN, STRING_PTR, STRING_WORDS,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit(&mut self) -> Result<String, String> {
        self.emit_prologue()?;
        self.line(format!("jmp {}", self.block_label(self.resources.entry)));
        for block_index in 0..self.resources.blocks.len() {
            let block = self.resources.blocks[block_index].clone();
            self.label(self.block_label(block.id));
            let mut pending_moves = BTreeSet::new();
            for (instruction_index, instruction) in block.instructions.iter().enumerate() {
                self.emit_instruction(
                    instruction,
                    &block.terminator,
                    &mut pending_moves,
                    block.id,
                    instruction_index,
                )?;
            }
            self.emit_terminator(block.id, &block.terminator, &mut pending_moves)?;
        }
        let return_label = format!(".Lvega_{}_return", self.function_index);
        self.label(return_label);
        self.line("leave");
        self.line("ret");
        let name = self.symbols[&self.resources.name].clone();
        Ok(format!(
            "\n.globl {name}\n.type {name}, @function\n{name}:\n{} .size {name}, .-{name}\n",
            self.body
        ))
    }

    pub(super) fn emit_prologue(&mut self) -> Result<(), String> {
        self.line("pushq %rbp");
        self.line("movq %rsp, %rbp");
        if self.frame.frame_bytes > 0 {
            self.line(format!("subq ${}, %rsp", self.frame.frame_bytes));
        }
        for (index, (_, local_type, parameter)) in self.resources.locals.iter().enumerate() {
            if *local_type == Type::String {
                let width = if *parameter == Some(ParamMode::Read) {
                    2
                } else {
                    STRING_WORDS
                };
                let base = self.frame.locals[index];
                for field_index in 0..width {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            } else if is_supported_map_type(local_type)
                || is_supported_list_type(local_type)
                || is_supported_option_type(local_type)
                || is_supported_struct_type(local_type, self.drop_plans)
                || is_supported_result_type(local_type, self.drop_plans)
            {
                let base = self.frame.locals[index];
                for field_index in 0..frame_width(local_type, *parameter, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            }
        }
        let for_index_slots = self.frame.for_indices.values().copied().collect::<Vec<_>>();
        for index_slot in for_index_slots {
            self.line(format!("movq $-1, {}", field(index_slot, 0)));
        }
        for expression in &self.resources.values {
            if expression.ty == Type::String {
                let base = self.frame.value(expression.id)?;
                for field_index in 0..STRING_WORDS {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            } else if is_supported_map_type(&expression.ty)
                || is_supported_list_type(&expression.ty)
                || is_supported_option_type(&expression.ty)
                || is_supported_struct_type(&expression.ty, self.drop_plans)
                || is_supported_result_type(&expression.ty, self.drop_plans)
            {
                let base = self.frame.value(expression.id)?;
                for field_index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            }
        }
        let mut register = 0usize;
        if self.resources.return_type == Type::String {
            let return_slot = self
                .frame
                .string_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno String"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_map_type(&self.resources.return_type) {
            let return_slot = self
                .frame
                .map_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno Map"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_list_type(&self.resources.return_type) {
            let return_slot = self
                .frame
                .list_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno List"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_option_type(&self.resources.return_type) {
            let return_slot = self
                .frame
                .option_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot sret Option"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_struct_type(&self.resources.return_type, self.drop_plans) {
            let return_slot = self
                .frame
                .struct_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot sret Struct"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_result_type(&self.resources.return_type, self.drop_plans) {
            let return_slot = self
                .frame
                .result_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot sret Result"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        }
        for parameter in &self.resources.params {
            let local = self.local_type(parameter.local)?;
            let base = self.frame.local(parameter.local)?;
            if local.1 == Type::String {
                match parameter.mode {
                    ParamMode::Read => {
                        if register + 1 >= 6 {
                            return Err(fail(self.function, "ABI String excede seis registros"));
                        }
                        self.line(format!(
                            "movq {}, {}",
                            crate::asm_codegen::ARG_REGS[register],
                            field(base, STRING_PTR)
                        ));
                        self.line(format!(
                            "movq {}, {}",
                            crate::asm_codegen::ARG_REGS[register + 1],
                            field(base, STRING_LEN)
                        ));
                        register += 2;
                    }
                    ParamMode::Own => {
                        if register >= 6 {
                            return Err(fail(self.function, "ABI String excede seis registros"));
                        }
                        self.move_from_pointer(crate::asm_codegen::ARG_REGS[register], base, true);
                        register += 1;
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro String mut no soportado"))
                    }
                }
            } else if is_supported_map_type(&local.1) {
                if register >= 6 {
                    return Err(fail(self.function, "ABI Map excede seis registros"));
                }
                let source_register = crate::asm_codegen::ARG_REGS[register];
                match parameter.mode {
                    ParamMode::Read => {
                        self.copy_map_from_pointer(source_register, base);
                    }
                    ParamMode::Own => {
                        self.move_map_from_pointer(source_register, base);
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro Map mut no soportado"));
                    }
                }
                register += 1;
            } else if is_supported_list_type(&local.1) {
                if register >= 6 {
                    return Err(fail(self.function, "ABI List excede seis registros"));
                }
                let source_register = crate::asm_codegen::ARG_REGS[register];
                match parameter.mode {
                    ParamMode::Read => self.copy_list_from_pointer(source_register, base),
                    ParamMode::Own => self.move_list_from_pointer(source_register, base),
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro List mut no soportado"));
                    }
                }
                register += 1;
            } else if is_supported_struct_type(&local.1, self.drop_plans) {
                if register >= 6 {
                    return Err(fail(
                        self.function,
                        "parámetro Struct excede los registros ABI",
                    ));
                }
                if parameter.mode == ParamMode::Own {
                    let ty = local.1.clone();
                    self.move_aggregate_from_pointer(
                        crate::asm_codegen::ARG_REGS[register],
                        base,
                        &ty,
                    )?;
                } else if parameter.mode == ParamMode::Read {
                    let width = frame_width(&local.1, Some(ParamMode::Read), self.drop_plans);
                    for index in 0..width {
                        self.line(format!(
                            "movq {}({}), %rax",
                            index * 8,
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        self.line(format!("movq %rax, {}", field(base, index)));
                    }
                } else {
                    return Err(fail(self.function, "parámetro Struct mut no soportado"));
                }
                register += 1;
            } else if is_supported_result_type(&local.1, self.drop_plans) {
                if parameter.mode != ParamMode::Own || register >= 6 {
                    return Err(fail(
                        self.function,
                        "Result ASM requiere parámetro own y un registro ABI",
                    ));
                }
                let source_register = crate::asm_codegen::ARG_REGS[register];
                let width = frame_width(&local.1, None, self.drop_plans);
                self.line(format!("movq {}, %r10", source_register));
                self.line("testq %r10, %r10");
                self.line("je .Lvega_string_invalid_owner");
                for index in 0..width {
                    self.line(format!("movq {}(%r10), %rax", index * 8));
                    self.line(format!("movq %rax, {}", field(base, index)));
                    self.line(format!("movq $0, {}(%r10)", index * 8));
                }
                self.line("movq $2, (%r10)");
                register += 1;
            } else {
                if register >= 6 {
                    return Err(fail(self.function, "ABI scalar excede seis registros"));
                }
                self.line(format!(
                    "movq {}, {}",
                    crate::asm_codegen::ARG_REGS[register],
                    field(base, 0)
                ));
                register += 1;
            }
        }
        Ok(())
    }
}
