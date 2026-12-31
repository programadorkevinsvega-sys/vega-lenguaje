use super::imports::{
    fail, field, is_supported_list_type, is_supported_struct_type, list_element_type, record_words,
    FunctionEmitter, OwnershipTerminator, Type, LIST_I64_ACTIVE, LIST_I64_CAP, LIST_I64_LEN,
    STRING_LEN, STRING_PTR, STRUCT_HEADER_WORDS,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_for_next_terminator(
        &mut self,
        block_id: u32,
        terminator: &OwnershipTerminator,
    ) -> Result<(), String> {
        match terminator {
            OwnershipTerminator::ForNext {
                iterable,
                pattern,
                mutable,
                body,
                exit,
            } => {
                let list_type = self.expression(*iterable)?.ty.clone();
                let element_type = list_element_type(&list_type)
                    .ok_or_else(|| fail(self.function, "ForNext requiere un List tipado"))?;
                let supported_element = matches!(element_type, Type::I64 | Type::String)
                    || is_supported_struct_type(element_type, self.drop_plans);
                if !is_supported_list_type(&list_type) || !supported_element || *mutable {
                    return Err(fail(
                        self.function,
                        format!("ForNext ASM requiere iteración read de List[Int] o List[Struct] verificado, recibió {list_type:?}"),
                    ));
                }
                let binding = match pattern {
                    crate::verified_ir::FrontendPattern::Bind(local)
                        if self.local_type(*local)?.1 == *element_type =>
                    {
                        Some(*local)
                    }
                    crate::verified_ir::FrontendPattern::Wildcard => None,
                    _ => {
                        return Err(fail(
                            self.function,
                            "patrón ForNext ASM incompatible con el elemento List",
                        ))
                    }
                };
                let list = self.list_storage(*iterable)?;
                let index_slot = *self.frame.for_indices.get(&block_id).ok_or_else(|| {
                    fail(
                        self.function,
                        "ForNext no tiene estado de iterador en el frame",
                    )
                })?;
                let initialize = self.fresh_label("for_next_initialize");
                let ready = self.fresh_label("for_next_ready");
                let done = self.fresh_label("for_next_done");
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rax", field(index_slot, 0)));
                self.line("testq %rax, %rax");
                self.line(format!("js {initialize}"));
                self.line(format!("jmp {ready}"));
                self.label(initialize);
                self.line(format!("movq $0, {}", field(index_slot, 0)));
                self.label(ready);
                self.line(format!("movq {}, %rax", field(index_slot, 0)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rcx", field(list, LIST_I64_LEN)));
                self.line("testq %rcx, %rcx");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rcx", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line("cmpq %rcx, %rax");
                self.line(format!("jae {done}"));
                if let Some(local) = binding {
                    self.line(format!("movq {}, %rcx", field(list, 0)));
                    self.line("testq %rcx, %rcx");
                    self.line("je .Lvega_string_invalid_owner");
                    let destination = self.frame.local(local)?;
                    if element_type == &Type::I64 {
                        self.line("movq (%rcx,%rax,8), %rdx");
                        self.line(format!("movq %rdx, {}", field(destination, 0)));
                    } else if element_type == &Type::String {
                        self.line(format!(
                            "imulq ${}, %rax",
                            record_words(element_type, self.drop_plans)
                                .ok_or_else(|| fail(self.function, "elemento List sin layout"))?
                                * 8
                        ));
                        self.line("jo .Lvega_string_invalid_owner");
                        self.line("addq %rax, %rcx");
                        self.line("cmpq $1, 48(%rcx)");
                        self.line("jne .Lvega_string_invalid_owner");
                        self.line("movq 0(%rcx), %rdx");
                        self.line(format!("movq %rdx, {}", field(destination, STRING_PTR)));
                        self.line("movq 8(%rcx), %rdx");
                        self.line(format!("movq %rdx, {}", field(destination, STRING_LEN)));
                    } else {
                        let words = record_words(element_type, self.drop_plans)
                            .ok_or_else(|| fail(self.function, "elemento List sin layout"))?;
                        self.line(format!("imulq ${}, %rax", words * 8));
                        self.line("jo .Lvega_string_invalid_owner");
                        self.line("addq %rax, %rcx");
                        for index in STRUCT_HEADER_WORDS..words {
                            self.line(format!("movq {}(%rcx), %rdx", index * 8));
                            self.line(format!("movq %rdx, {}", field(destination, index)));
                        }
                    }
                }
                self.line(format!("incq {}", field(index_slot, 0)));
                self.line(format!("jmp {}", self.block_label(*body)));
                self.label(done);
                self.line(format!("movq $-1, {}", field(index_slot, 0)));
                self.line(format!("jmp {}", self.block_label(*exit)));
            }
            _ => {
                return Err(fail(
                    self.function,
                    "terminator dispatch inconsistente para ForNext ASM",
                ))
            }
        }
        Ok(())
    }
}
