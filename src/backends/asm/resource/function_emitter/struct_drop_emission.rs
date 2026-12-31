use super::imports::{
    drop_body_for_layout, fail, field, layout_words, list_runtime_name, map_runtime_name,
    type_from_layout, FunctionEmitter, LayoutType, STRUCT_HEADER_WORDS,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_struct_drop_layout(
        &mut self,
        base: isize,
        layout: &LayoutType,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let crate::drop_glue::DropGlueBody::Struct { fields } =
            drop_body_for_layout(layout, self.drop_plans).ok_or_else(|| {
                fail(
                    self.function,
                    format!("Drop glue Struct no encontrado: {layout:?}"),
                )
            })?
        else {
            return Err(fail(
                self.function,
                format!("Drop glue no es Struct: {layout:?}"),
            ));
        };
        let done = self.fresh_label("struct_drop_done");
        let active = self.fresh_label("struct_drop_active");
        self.line(format!("cmpq $1, {}", field(base, 3)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        let mut offset = STRUCT_HEADER_WORDS;
        for (field_index, field_layout) in fields.iter().enumerate() {
            let field_base = base + (offset as isize) * 8;
            match &field_layout.ty {
                LayoutType::String => {
                    self.emit_drop(field_base, block, instruction + field_index + 1, true);
                }
                LayoutType::Named { .. }
                    if matches!(
                        drop_body_for_layout(&field_layout.ty, self.drop_plans),
                        Some(crate::drop_glue::DropGlueBody::Struct { .. })
                    ) =>
                {
                    self.emit_struct_drop_layout(
                        field_base,
                        &field_layout.ty,
                        block,
                        instruction + field_index + 1,
                        true,
                    )?;
                }
                LayoutType::Named { name, args } if name == "List" && args.len() == 1 => {
                    let field_ty = type_from_layout(&field_layout.ty)
                        .ok_or_else(|| fail(self.function, "campo List sin tipo ASM"))?;
                    let runtime = list_runtime_name(&field_ty)
                        .ok_or_else(|| fail(self.function, "List de campo sin runtime ASM"))?;
                    self.line(format!("leaq {}(%rbp), %rdi", field_base));
                    self.line(format!("call {runtime}_drop"));
                }
                LayoutType::Named { name, args } if name == "Map" && args.len() == 2 => {
                    let field_ty = type_from_layout(&field_layout.ty)
                        .ok_or_else(|| fail(self.function, "campo Map sin tipo ASM"))?;
                    let runtime = map_runtime_name(&field_ty)
                        .ok_or_else(|| fail(self.function, "Map de campo sin runtime ASM"))?;
                    self.line(format!("leaq {}(%rbp), %rdi", field_base));
                    self.line(format!("call {runtime}_drop"));
                }
                LayoutType::I64 | LayoutType::Bool => {}
                other => {
                    return Err(fail(
                        self.function,
                        format!("Drop de campo Struct ASM no soportado: {other:?}"),
                    ));
                }
            }
            offset =
                offset
                    .checked_add(layout_words(&field_layout.ty, self.drop_plans).ok_or_else(
                        || fail(self.function, "tamaño de campo Struct no verificado"),
                    )?)
                    .ok_or_else(|| fail(self.function, "overflow en layout Struct"))?;
        }
        let width = layout_words(layout, self.drop_plans)
            .ok_or_else(|| fail(self.function, "tamaño de Struct no verificado"))?;
        for index in 0..width {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
        Ok(())
    }
}
