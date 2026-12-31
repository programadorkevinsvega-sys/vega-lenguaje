use super::c_move_symbol;
use super::err;
use super::ident;
use super::local_name;
use super::option_payload_type;
use super::result_types;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_owner_move(&mut self, instruction: &ResourceInstruction) -> Result<()> {
        match instruction {
            ResourceInstruction {
                kind: ResourceInstructionKind::MoveOwner { place },
                ..
            } => {
                let (_, mode) = self.local_type(place.local)?;
                if mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        "MoveOwner no puede consumir un parámetro read",
                    ));
                }
                let source = if place.projections.is_empty() {
                    let (ty, _) = self.local_type(place.local)?;
                    if !matches!(
                        ty,
                        Type::String
                            | Type::Resource(_)
                            | Type::Vega {
                                ownership: crate::verified_ir::ValueOwnership::Owned,
                                ..
                            }
                    ) {
                        return Err(err(
                            &self.source.name,
                            "MoveOwner requiere un slot propietario",
                        ));
                    }
                    local_name(place.local)
                } else if let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] =
                    place.projections.as_slice()
                {
                    let root_type = self.local_type(place.local)?.0;
                    if let Some(payload_type) = option_payload_type(root_type) {
                        if variant != "Some" || c_move_symbol(payload_type).is_none() {
                            return Err(err(
                                &self.source.name,
                                "MoveOwner de Option requiere Some con movimiento verificado",
                            ));
                        }
                        let source = format!("{}.value", local_name(place.local));
                        self.output.push_str(&format!("    if (!{}.active || !{}.is_some) lg_panic(\"MoveOwner de Option inválido\");\n    {}.is_some = false;\n", local_name(place.local), local_name(place.local), local_name(place.local)));
                        source
                    } else {
                        let (ok_type, error_type) = result_types(root_type).ok_or_else(|| {
                            err(&self.source.name, "MoveOwner de variante requiere Result C")
                        })?;
                        let payload_type = match variant.as_str() {
                            "Ok" => ok_type,
                            "Err" => error_type,
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    format!("variante MoveOwner C no soportada: {variant}"),
                                ));
                            }
                        };
                        if c_move_symbol(payload_type).is_none() {
                            return Err(err(
                                &self.source.name,
                                format!("payload Result::{variant} no tiene movimiento C"),
                            ));
                        }
                        format!(
                            "{}.as.{}_v",
                            local_name(place.local),
                            if variant == "Ok" { "ok" } else { "err" }
                        )
                    }
                } else {
                    let mut fields = Vec::with_capacity(place.projections.len());
                    for projection in &place.projections {
                        match projection {
                            crate::ownership_cfg::Projection::Field(name) => {
                                fields.push(name.clone())
                            }
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    format!(
                                        "proyección MoveOwner no soportada por C: {:?}",
                                        projection
                                    ),
                                ))
                            }
                        }
                    }
                    let expected = format!(
                        "{}.{}",
                        local_name(place.local),
                        fields
                            .iter()
                            .map(|field| format!("f_{}", ident(field)))
                            .collect::<Vec<_>>()
                            .join(".")
                    );
                    let field_expression = self
                        .resource
                        .values
                        .iter()
                        .find(|expression| {
                            self.local_field_path(expression.id)
                                .is_some_and(|(local, path)| local == place.local && path == fields)
                        })
                        .ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!(
                                    "MoveOwner no encuentra expresión tipada para el campo {}",
                                    expected
                                ),
                            )
                        })?;
                    if c_move_symbol(&field_expression.ty).is_none()
                        || field_expression.access != crate::resource_ir::ResourceAccess::Own
                    {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "campo {} no tiene movimiento propietario C verificado",
                                expected
                            ),
                        ));
                    }
                    expected
                };
                if let Some(remaining) = self.remaining_move_events.get_mut(&place.local) {
                    *remaining = remaining.saturating_sub(1);
                }
                let completed = self.completed_moves.entry(place.local).or_default();
                if *completed > 0 {
                    *completed -= 1;
                } else {
                    self.pending_moves
                        .entry(place.local)
                        .or_default()
                        .push(source);
                }
                Ok(())
            }
            _ => unreachable!(),
        }
    }
}
