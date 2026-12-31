use super::c_move_symbol;
use super::err;
use super::ident;
use super::is_supported_option;
use super::is_supported_result;
use super::layout_type_resource_type;
use super::local_name;
use super::option_payload_type;
use super::result_types;
use super::type_mangle;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_owner_reads(&mut self, instruction: &ResourceInstruction) -> Result<()> {
        match instruction {
            ResourceInstruction {
                kind: ResourceInstructionKind::ReadOwner { place },
                ..
            } => {
                if let [crate::ownership_cfg::Projection::VariantField { variant, index }] =
                    place.projections.as_slice()
                {
                    let root_type = self.local_type(place.local)?.0;
                    let root = self.local_access(place.local);
                    let (field_type, source) = if let Some(payload) = option_payload_type(root_type)
                    {
                        if variant != "Some" || *index != 0 {
                            return Err(err(
                                &self.source.name,
                                "ReadOwner Option con variante/campo inválido",
                            ));
                        }
                        (payload.clone(), format!("{}.value", root))
                    } else if let Some((ok, error)) = result_types(root_type) {
                        if *index != 0 {
                            return Err(err(
                                &self.source.name,
                                "ReadOwner Result con índice inválido",
                            ));
                        }
                        let field = match variant.as_str() {
                            "Ok" => ok,
                            "Err" => error,
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "ReadOwner Result con variante inválida",
                                ))
                            }
                        };
                        (
                            field.clone(),
                            format!(
                                "{}.as.{}_v",
                                root,
                                if variant == "Ok" { "ok" } else { "err" }
                            ),
                        )
                    } else {
                        let layout_name = type_mangle(root_type)
                            .ok_or_else(|| err(&self.source.name, "ReadOwner enum sin tipo C"))?;
                        let layout = self
                            .layouts
                            .iter()
                            .find(|layout| layout.name == layout_name)
                            .ok_or_else(|| err(&self.source.name, "ReadOwner enum sin layout"))?;
                        let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } =
                            &layout.kind
                        else {
                            return Err(err(&self.source.name, "ReadOwner requiere enum"));
                        };
                        let variant_layout = variants
                            .iter()
                            .find(|candidate| candidate.name == *variant)
                            .ok_or_else(|| err(&self.source.name, "ReadOwner enum sin variante"))?;
                        let field =
                            variant_layout.fields.get(*index as usize).ok_or_else(|| {
                                err(&self.source.name, "ReadOwner enum con índice inválido")
                            })?;
                        (
                            layout_type_resource_type(&field.ty).ok_or_else(|| {
                                err(&self.source.name, "ReadOwner payload no concreto")
                            })?,
                            format!("{}.as.{}.f{}", root, ident(variant), index),
                        )
                    };
                    self.pending_pattern_reads.push((source, field_type));
                }
                Ok(())
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::InitializeOwner { place },
                ..
            } => {
                if let Some((source, source_type)) = self.pending_pattern_reads.pop() {
                    let (target_type, mode) = self.local_type(place.local)?;
                    if target_type != &source_type || mode == Some(ParamMode::Read) {
                        return Err(err(
                            &self.source.name,
                            "InitializeOwner del patrón no coincide con payload verificado",
                        ));
                    }
                    if source_type.is_resource() {
                        let movement = c_move_symbol(&source_type).ok_or_else(|| {
                            err(&self.source.name, "payload propietario sin movimiento C")
                        })?;
                        self.output.push_str(&format!(
                            "    {} = {}(&{});\n",
                            local_name(place.local),
                            movement,
                            source
                        ));
                    } else {
                        self.output.push_str(&format!(
                            "    {} = {};\n",
                            local_name(place.local),
                            source
                        ));
                    }
                }
                Ok(())
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::BorrowOwner { .. },
                ..
            }
            | ResourceInstruction {
                kind: ResourceInstructionKind::EndResourceBorrow { .. },
                ..
            } => Ok(()),
            ResourceInstruction {
                kind: ResourceInstructionKind::AssumeVariant { place, variant },
                ..
            } => {
                let ty = self.local_type(place.local)?.0;
                let supported_option =
                    is_supported_option(ty) && matches!(variant.as_str(), "Some" | "None");
                let supported_result =
                    is_supported_result(ty) && matches!(variant.as_str(), "Ok" | "Err");
                let supported_enum = type_mangle(ty).and_then(|name| self.layouts.iter().find(|layout| layout.name == name)).is_some_and(|layout| matches!(&layout.kind, crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } if variants.iter().any(|candidate| candidate.name == *variant)));
                if !supported_option && !supported_result && !supported_enum {
                    return Err(err(
                        &self.source.name,
                        format!("AssumeVariant C no soporta {:?}::{variant}", ty),
                    ));
                }
                Ok(())
            }
            _ => unreachable!(),
        }
    }
}
