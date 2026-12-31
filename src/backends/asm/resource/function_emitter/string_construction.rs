use super::imports::{
    fail, field, is_error_type, owner_kind, BTreeSet, FunctionEmitter, LocalId, Type, ValueId,
    STRING_ACTIVE, STRING_HEAP, STRING_LEN, STRING_OWNER_FUNCTION, STRING_OWNER_INDEX,
    STRING_OWNER_KIND, STRING_PTR,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_concat(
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

    pub(super) fn emit_error_value(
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
