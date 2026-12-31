use super::imports::{
    fail, field, frame_width, is_list_i64, is_supported_option_type, is_supported_result_type,
    is_supported_struct_type, option_payload_type, result_payload_words, result_types, BTreeSet,
    FunctionEmitter, LocalId, ResourceInstruction, Type, LIST_I64_ACTIVE, LIST_I64_CAP,
    LIST_I64_LEN,
};
use crate::resource_ir::ResourceInstructionKind;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_assignment_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        match instruction {
            ResourceInstruction {
                kind: ResourceInstructionKind::AssignLocal { local, value },
                ..
            } => {
                let local_ty = self.local_type(*local)?.1.clone();
                if (!matches!(local_ty, Type::I64 | Type::Bool)
                    && !is_supported_option_type(&local_ty))
                    || self.expression(*value)?.ty != local_ty
                {
                    return Err(fail(
                        self.function,
                        "AssignLocal solo admite Int, Bool y Option[Int]",
                    ));
                }
                self.emit_expression(*value, pending_moves)?;
                let width = frame_width(&local_ty, None, self.drop_plans);
                for index in 0..width {
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(*value)?, index)
                    ));
                    self.line(format!(
                        "movq %rax, {}",
                        field(self.frame.local(*local)?, index)
                    ));
                }
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::AssignPlace { target, value },
                ..
            } => {
                let target_expression = self.expression(*target)?.clone();
                if let crate::resource_ir::ResourceValueOperation::Index { base, index } =
                    target_expression.kind
                {
                    let list_type = self.expression(base)?.ty.clone();
                    let value_type = self.expression(*value)?.ty.clone();
                    if !is_list_i64(&list_type)
                        || target_expression.ty != Type::I64
                        || value_type != Type::I64
                    {
                        return Err(fail(
                            self.function,
                            "AssignPlace indexado ASM solo admite List[Int] con valor Int",
                        ));
                    }
                    self.emit_expression(index, pending_moves)?;
                    self.emit_expression(*value, pending_moves)?;
                    let list = self.list_storage(base)?;
                    let index_slot = self.value_storage(index)?;
                    self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                    self.line("jne .Lvega_string_invalid_owner");
                    self.line(format!("movq {}, %rcx", field(index_slot, 0)));
                    self.line("testq %rcx, %rcx");
                    self.line("js .Lvega_string_invalid_owner");
                    self.line(format!("cmpq {}, %rcx", field(list, LIST_I64_LEN)));
                    self.line("jae .Lvega_string_invalid_owner");
                    self.line(format!("movq {}, %rax", field(list, LIST_I64_LEN)));
                    self.line("testq %rax, %rax");
                    self.line("js .Lvega_string_invalid_owner");
                    self.line(format!("cmpq {}, %rax", field(list, LIST_I64_CAP)));
                    self.line("ja .Lvega_string_invalid_owner");
                    self.line(format!("movq {}, %r10", field(list, 0)));
                    self.line("testq %r10, %r10");
                    self.line("je .Lvega_string_invalid_owner");
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(*value)?, 0)
                    ));
                    self.line("movq %rax, (%r10,%rcx,8)");
                    self.emitted.insert(*target);
                    return Ok(());
                }
                let crate::resource_ir::ResourceValueOperation::Field { .. } =
                    target_expression.kind
                else {
                    return Err(fail(
                        self.function,
                        "AssignPlace ASM requiere un campo Struct",
                    ));
                };
                let (local, offset, target_ty) = self.local_field_location(*target)?;
                let value_ty = self.expression(*value)?.ty.clone();
                if target_ty != value_ty {
                    return Err(fail(
                        self.function,
                        "AssignPlace cambia el tipo concreto del campo",
                    ));
                }
                let destination = self.frame.local(local)? + offset;
                if value_ty == Type::String {
                    self.emit_owned_expression(*value, pending_moves)?;
                    self.move_record(self.value_storage(*value)?, destination);
                } else if is_supported_struct_type(&value_ty, self.drop_plans) {
                    self.emit_owned_expression(*value, pending_moves)?;
                    self.emit_move_aggregate(self.value_storage(*value)?, destination, &value_ty)?;
                } else if matches!(value_ty, Type::I64 | Type::Bool) {
                    self.emit_expression(*value, pending_moves)?;
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(*value)?, 0)
                    ));
                    self.line(format!("movq %rax, {}", field(destination, 0)));
                } else {
                    return Err(fail(
                        self.function,
                        format!("AssignPlace Struct ASM no soportado: {value_ty:?}"),
                    ));
                }
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::AssumeVariant { place, variant },
                ..
            } => {
                let owner_ty = &self.local_type(place.local)?.1;
                let (ok_ty, error_ty) = result_types(owner_ty)
                    .filter(|_| is_supported_result_type(owner_ty, self.drop_plans))
                    .ok_or_else(|| fail(self.function, "AssumeVariant ASM requiere Result"))?;
                if !place.projections.is_empty() {
                    return Err(fail(self.function, "AssumeVariant solo admite Result raíz"));
                }
                let expected = match variant.as_str() {
                    "Ok" => {
                        let _ = ok_ty;
                        1
                    }
                    "Err" => {
                        let _ = error_ty;
                        0
                    }
                    _ => return Err(fail(self.function, "variante Result desconocida")),
                };
                let source = self.frame.local(place.local)?;
                self.line(format!("cmpq ${expected}, {}", field(source, 0)));
                self.line("jne .Lvega_string_invalid_owner");
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::BindPattern { source, local },
                ..
            } => {
                let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] =
                    source.projections.as_slice()
                else {
                    return Err(fail(
                        self.function,
                        "BindPattern ASM requiere payload VariantField[0]",
                    ));
                };
                let source_ty = &self.local_type(source.local)?.1;
                let (payload_ty, consumes_payload, consumed_tag) = if let Some(payload) =
                    option_payload_type(source_ty).filter(|_| is_supported_option_type(source_ty))
                {
                    if variant != "Some" {
                        return Err(fail(self.function, "BindPattern Option requiere Some"));
                    }
                    (payload, payload.is_resource(), 0)
                } else {
                    let (ok_ty, err_ty) = result_types(source_ty)
                        .filter(|_| is_supported_result_type(source_ty, self.drop_plans))
                        .ok_or_else(|| {
                            fail(self.function, "BindPattern ASM requiere Result u Option")
                        })?;
                    let payload_ty = match variant.as_str() {
                        "Ok" => ok_ty,
                        "Err" => err_ty,
                        _ => {
                            return Err(fail(self.function, "BindPattern Result variante inválida"))
                        }
                    };
                    (payload_ty, true, 2)
                };
                let binding_ty = self.local_type(*local)?.1.clone();
                if binding_ty != *payload_ty || binding_ty == Type::Unit {
                    return Err(fail(
                        self.function,
                        "binding Result ASM incompatible con payload",
                    ));
                }
                let source_base = self.frame.local(source.local)? + 8;
                let destination = self.frame.local(*local)?;
                let width = result_payload_words(payload_ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload BindPattern sin layout"))?;
                for index in 0..width {
                    self.line(format!("movq {}, %rax", field(source_base, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    if consumes_payload {
                        self.line(format!("movq $0, {}", field(source_base, index)));
                    }
                }
                if consumes_payload {
                    self.line(format!(
                        "movq ${}, {}",
                        consumed_tag,
                        field(self.frame.local(source.local)?, 0)
                    ));
                }
            }
            _ => {
                return Err(fail(
                    self.function,
                    "instruction dispatch inconsistente para assignment ASM",
                ))
            }
        }
        Ok(())
    }
}
