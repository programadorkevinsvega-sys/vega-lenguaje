use super::imports::{
    fail, field, frame_width, is_error_type, is_supported_list_type, is_supported_map_type,
    is_supported_option_type, is_supported_result_type, is_supported_struct_type, layout_type,
    list_runtime_name, map_runtime_name, option_payload_type, result_types, FunctionEmitter, Type,
    LIST_I64_ACTIVE, MAP_I64_ACTIVE, STRING_ACTIVE, STRING_HEAP, STRING_PTR, STRING_WORDS,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_drop(
        &mut self,
        base: isize,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) {
        let _ = (block, instruction);
        let done = self.fresh_label("drop_done");
        let active = self.fresh_label("drop_active");
        let skip_free = self.fresh_label("drop_clear");
        self.line(format!("cmpq $1, {}", field(base, STRING_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("cmpq $0, {}", field(base, STRING_HEAP)));
        self.line(format!("je {skip_free}"));
        self.line(format!("cmpq $1, {}", field(base, STRING_HEAP)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %rdi", field(base, STRING_PTR)));
        self.line("testq %rdi, %rdi");
        self.line("je .Lvega_string_invalid_owner");
        self.line("call free@PLT");
        self.label(skip_free);
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
    }

    pub(super) fn emit_map_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) {
        let done = format!(
            ".Lvega_{}_map_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let runtime = map_runtime_name(ty).expect("supported Map runtime");
        let active = format!(
            ".Lvega_{}_map_drop_{}_{}_active",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $1, {}", field(base, MAP_I64_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("leaq {}(%rbp), %rdi", base));
        self.line(format!("call {runtime}_drop"));
        self.label(done);
    }

    pub(super) fn emit_list_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) {
        let done = format!(
            ".Lvega_{}_list_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let runtime = list_runtime_name(ty).expect("supported List runtime");
        let active = format!(
            ".Lvega_{}_list_drop_{}_{}_active",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $1, {}", field(base, LIST_I64_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("leaq {}(%rbp), %rdi", base));
        self.line(format!("call {runtime}_drop"));
        self.label(done);
    }

    pub(super) fn emit_option_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let payload = option_payload_type(ty)
            .filter(|_| is_supported_option_type(ty))
            .ok_or_else(|| fail(self.function, format!("Option sin Drop ASM: {ty:?}")))?;
        let done = format!(
            ".Lvega_{}_option_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let present = format!(
            ".Lvega_{}_option_drop_{}_{}_present",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $0, {}", field(base, 0)));
        self.line(format!("je {done}"));
        self.line(format!("cmpq $1, {}", field(base, 0)));
        self.line(format!("je {present}"));
        self.line("jmp .Lvega_string_invalid_owner");
        self.label(present);
        let payload_base = base + 8;
        if *payload == Type::String {
            self.emit_drop(payload_base, block, instruction, true);
        } else if is_supported_map_type(payload) {
            self.emit_map_drop(payload_base, payload, block, instruction, true);
        } else if is_supported_list_type(payload) {
            self.emit_list_drop(payload_base, payload, block, instruction, true);
        } else if !matches!(payload, Type::I64 | Type::Bool) {
            return Err(fail(
                self.function,
                format!("Drop de Option no soportado: {ty:?}"),
            ));
        }
        for index in 0..frame_width(ty, None, self.drop_plans) {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
        if !conditional {
            self.line(format!("cmpq $0, {}", field(base, 0)));
            self.line("jne .Lvega_string_invalid_owner");
        }
        Ok(())
    }

    pub(super) fn emit_result_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let (ok_type, error_type) = result_types(ty)
            .filter(|_| is_supported_result_type(ty, self.drop_plans))
            .ok_or_else(|| fail(self.function, format!("Result sin Drop ASM: {ty:?}")))?;
        let inactive = self.fresh_label("result_drop_inactive");
        let ok = self.fresh_label("result_drop_ok");
        let done = self.fresh_label("result_drop_done");
        self.line(format!("cmpq $2, {}", field(base, 0)));
        self.line(format!("je {inactive}"));
        self.line(format!("cmpq $1, {}", field(base, 0)));
        self.line(format!("je {ok}"));
        self.line(format!("cmpq $0, {}", field(base, 0)));
        self.line(format!("jne {}", ".Lvega_string_invalid_owner"));
        self.emit_result_payload_drop(base + 8, error_type, block, instruction)?;
        self.line(format!("jmp {done}"));
        self.label(ok);
        self.emit_result_payload_drop(base + 8, ok_type, block, instruction)?;
        self.line(format!("jmp {done}"));
        self.label(inactive);
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        } else {
            self.line(format!("jmp {done}"));
        }
        self.label(done);
        for index in 0..frame_width(ty, None, self.drop_plans) {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        Ok(())
    }

    pub(super) fn emit_result_payload_drop(
        &mut self,
        base: isize,
        payload: &Type,
        block: u32,
        instruction: usize,
    ) -> Result<(), String> {
        if payload == &Type::Unit || matches!(payload, Type::I64 | Type::Bool) {
            return Ok(());
        }
        if payload == &Type::String || is_error_type(payload) {
            self.emit_drop(base, block, instruction, true);
        } else if is_supported_map_type(payload) {
            self.emit_map_drop(base, payload, block, instruction, true);
        } else if is_supported_list_type(payload) {
            self.emit_list_drop(base, payload, block, instruction, true);
        } else if is_supported_option_type(payload) {
            self.emit_option_drop(base, payload, block, instruction, true)?;
        } else if is_supported_result_type(payload, self.drop_plans) {
            self.emit_result_drop(base, payload, block, instruction, true)?;
        } else if is_supported_struct_type(payload, self.drop_plans) {
            let layout = layout_type(payload)
                .ok_or_else(|| fail(self.function, "payload Struct de Result sin layout"))?;
            self.emit_struct_drop_layout(base, &layout, block, instruction, true)?;
        } else {
            return Err(fail(
                self.function,
                format!("payload Result sin Drop ASM: {payload:?}"),
            ));
        }
        Ok(())
    }
}
