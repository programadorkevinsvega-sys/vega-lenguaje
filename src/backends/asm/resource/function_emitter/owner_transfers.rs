use super::imports::{
    fail, field, frame_width, is_supported_result_type, FunctionEmitter, Type, STRING_ACTIVE,
    STRING_WORDS, STRUCT_HEADER_WORDS,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn move_from_pointer(
        &mut self,
        source_register: &str,
        destination: isize,
        check: bool,
    ) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        if check {
            self.line(format!("cmpq $1, {}(%r10)", STRING_ACTIVE * 8));
            self.line("jne .Lvega_string_invalid_owner");
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    pub(super) fn move_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    pub(super) fn move_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    pub(super) fn emit_move_aggregate(
        &mut self,
        source: isize,
        destination: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        if source == destination {
            return Ok(());
        }
        if width < STRUCT_HEADER_WORDS {
            return Err(fail(self.function, "Struct ASM sin header de ownership"));
        }
        self.line(format!("cmpq $1, {}", field(source, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}", field(source, index)));
        }
        Ok(())
    }

    pub(super) fn move_aggregate_from_pointer(
        &mut self,
        source_register: &str,
        destination: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", 3 * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
        Ok(())
    }

    pub(super) fn move_aggregate_to_pointer(
        &mut self,
        source: isize,
        pointer_slot: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}", field(source, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}", field(source, index)));
        }
        Ok(())
    }

    pub(super) fn move_result_to_pointer(
        &mut self,
        source: isize,
        pointer_slot: isize,
        ty: &Type,
    ) -> Result<(), String> {
        if !is_supported_result_type(ty, self.drop_plans) {
            return Err(fail(
                self.function,
                "retorno Result carece de layout/Drop verificado",
            ));
        }
        let width = frame_width(ty, None, self.drop_plans);
        let valid = self.fresh_label("result_return_valid");
        self.line(format!("cmpq $0, {}", field(source, 0)));
        self.line(format!("je {valid}"));
        self.line(format!("cmpq $1, {}", field(source, 0)));
        self.line("jne .Lvega_string_invalid_owner");
        self.label(valid);
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
            self.line(format!("movq $0, {}", field(source, index)));
        }
        self.line(format!("movq $2, {}", field(source, 0)));
        Ok(())
    }
}
