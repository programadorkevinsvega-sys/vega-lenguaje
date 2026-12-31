use super::c_move_symbol;
use super::err;
use super::ident;
use super::is_list_i64;
use super::layout_type_resource_type;
use super::local_name;
use super::option_payload_type;
use super::result_types;
use super::ssa_name;
use super::type_mangle;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_pattern_assignment(
        &mut self,
        instruction: &ResourceInstruction,
    ) -> Result<()> {
        match instruction {
            ResourceInstruction {
                kind: ResourceInstructionKind::BindPattern { source, local },
                ..
            } => {
                let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] =
                    source.projections.as_slice()
                else {
                    return Err(err(
                        &self.source.name,
                        format!("proyección BindPattern Result no soportada: {:?}", source),
                    ));
                };
                let owner_type = self.local_type(source.local)?.0;
                let option_payload = option_payload_type(owner_type).cloned();
                let (payload_type, source_value) = if let Some(payload_type) = option_payload {
                    if variant != "Some" {
                        return Err(err(
                            &self.source.name,
                            "BindPattern de Option requiere Some",
                        ));
                    }
                    (
                        payload_type,
                        format!("{}.value", self.local_access(source.local)),
                    )
                } else if let Some((ok_type, error_type)) = result_types(owner_type) {
                    let payload_type = match variant.as_str() {
                        "Ok" => ok_type,
                        "Err" => error_type,
                        _ => {
                            return Err(err(
                                &self.source.name,
                                format!("variante Result desconocida: {variant}"),
                            ))
                        }
                    };
                    (
                        payload_type.clone(),
                        format!(
                            "{}.as.{}_v",
                            self.local_access(source.local),
                            if variant == "Ok" { "ok" } else { "err" }
                        ),
                    )
                } else {
                    let enum_name = type_mangle(owner_type).ok_or_else(|| {
                        err(&self.source.name, "BindPattern requiere enum tipado")
                    })?;
                    let layout = self
                        .layouts
                        .iter()
                        .find(|layout| layout.name == enum_name)
                        .ok_or_else(|| err(&self.source.name, "BindPattern enum sin layout"))?;
                    let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } =
                        &layout.kind
                    else {
                        return Err(err(&self.source.name, "BindPattern requiere layout enum"));
                    };
                    let enum_variant = variants
                        .iter()
                        .find(|item| item.name == *variant)
                        .ok_or_else(|| err(&self.source.name, "BindPattern enum sin variante"))?;
                    let field = enum_variant
                        .fields
                        .first()
                        .ok_or_else(|| err(&self.source.name, "BindPattern enum sin payload"))?;
                    let payload_type = layout_type_resource_type(&field.ty)
                        .ok_or_else(|| err(&self.source.name, "BindPattern payload no concreto"))?;
                    (
                        payload_type,
                        format!(
                            "{}.as.{}.f0",
                            self.local_access(source.local),
                            ident(variant)
                        ),
                    )
                };
                if self.local_type(*local)?.0 != &payload_type {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "binding {} no coincide con payload Result::{variant}",
                            local.0
                        ),
                    ));
                }
                let source_value = if let Some(registered_move) = self
                    .pending_moves
                    .get_mut(&source.local)
                    .and_then(|moves| moves.pop())
                {
                    if registered_move != source_value {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "BindPattern Result no coincide con MoveOwner: {} != {}",
                                registered_move, source_value
                            ),
                        ));
                    }
                    registered_move
                } else {
                    source_value
                };
                if payload_type.is_resource() {
                    let move_symbol = c_move_symbol(&payload_type)
                        .ok_or_else(|| err(&self.source.name, "payload Result sin movimiento C"))?;
                    self.output.push_str(&format!(
                        "    {} = {}(&{});\n",
                        local_name(*local),
                        move_symbol,
                        source_value
                    ));
                    if option_payload_type(owner_type).is_some() {
                        self.output.push_str(&format!(
                            "    {}.is_some = false;\n",
                            local_name(source.local)
                        ));
                    }
                } else {
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        source_value
                    ));
                }
                Ok(())
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::AssignPlace { target, value },
                ..
            } => {
                let target_expression = self.expression(*target)?.clone();
                if matches!(
                    &target_expression.kind,
                    crate::resource_ir::ResourceValueOperation::Field { .. }
                ) {
                    let (local, fields) = self.local_field_path(*target).ok_or_else(|| {
                        err(
                            &self.source.name,
                            "asignación de campo requiere una proyección local",
                        )
                    })?;
                    let destination = format!(
                        "{}.{}",
                        local_name(local),
                        fields
                            .iter()
                            .map(|field| format!("f_{}", ident(field)))
                            .collect::<Vec<_>>()
                            .join(".")
                    );
                    let value_type = &self.expression(*value)?.ty;
                    if value_type != &target_expression.ty {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "AssignPlace cambia el tipo del campo {:?} a {:?}",
                                target_expression.ty, value_type
                            ),
                        ));
                    }
                    if target_expression.ty.is_resource() {
                        let transferred = self.owned_expression(*value)?;
                        self.output
                            .push_str(&format!("    {} = {};\n", destination, transferred));
                    } else {
                        self.emit_expression(*value)?;
                        self.output.push_str(&format!(
                            "    {} = {};\n",
                            destination,
                            ssa_name(*value)
                        ));
                    }
                    return Ok(());
                }
                let crate::resource_ir::ResourceValueOperation::Index { base, index } =
                    &target_expression.kind
                else {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignPlace ValueId {} no soportado fuera de List[Int] indexado",
                            target.0
                        ),
                    ));
                };
                let base = *base;
                let index = *index;
                if !is_list_i64(&self.expression(base)?.ty)
                    || self.expression(index)?.ty != Type::I64
                    || self.expression(*value)?.ty != Type::I64
                {
                    return Err(err(
                        &self.source.name,
                        "AssignPlace indexado requiere List[Int], índice Int y valor Int",
                    ));
                }
                self.emit_expression(index)?;
                self.emit_expression(*value)?;
                let list = self.list_mut_expression(base)?;
                self.output.push_str(&format!(
                    "    lg_list_i64_set({}, ssa_{}, ssa_{});\n",
                    list, index.0, value.0
                ));
                Ok(())
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListMutate {
                        call,
                        container,
                        operation,
                        arguments,
                        inserted_id,
                    },
                ..
            } => self.emit_list_mutation(*call, *container, *operation, arguments, *inserted_id),
            _ => unreachable!(),
        }
    }
}
