use super::c_move_symbol;
use super::c_owned_drop;
use super::c_owned_type;
use super::err;
use super::ident;
use super::is_option_i64;
use super::local_name;
use super::map_types;
use super::ssa_name;
use super::BTreeSet;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_owner_drop_assign(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        match instruction {
            ResourceInstruction {
                kind: ResourceInstructionKind::DropOwner { place, ty, .. },
                ..
            } => {
                if self.for_struct_bindings.contains_key(&place.local) {
                    return Ok(());
                }
                if let crate::ownership_cfg::OwnershipTerminator::Return(Some(value)) = terminator {
                    if self.value_returns_from_local(*value, place.local) {
                        return Ok(());
                    }
                    if place.projections.is_empty()
                        && self.value_uses_local(*value, place.local, &mut BTreeSet::new())
                    {
                        self.deferred_return_drops.push((place.local, ty.clone()));
                        return Ok(());
                    }
                }
                if !place.projections.is_empty() {
                    let (container_ty, _) = self.local_type(place.local)?;
                    let map_entry_drop_is_owned_by_mutation = place.projections.as_slice()
                        == [crate::ownership_cfg::Projection::DynamicIndex]
                        && map_types(container_ty)
                            .is_some_and(|(key, value)| ty == key || ty == value);
                    if map_entry_drop_is_owned_by_mutation {
                        // MapInsert/MapMutate execute the verified replacement/removal
                        // and retire the dynamic key/value IDs together with their Drop.
                        // Emitting a second projected drop here would double-free the entry.
                        return Ok(());
                    }
                    if place.projections.iter().all(|projection| {
                        matches!(projection, crate::ownership_cfg::Projection::Field(_))
                    }) {
                        let field_path = format!(
                            "{}.{}",
                            local_name(place.local),
                            place
                                .projections
                                .iter()
                                .map(|projection| match projection {
                                    crate::ownership_cfg::Projection::Field(name) => {
                                        format!("f_{}", ident(name))
                                    }
                                    _ => unreachable!(),
                                })
                                .collect::<Vec<_>>()
                                .join(".")
                        );
                        let drop = c_owned_drop(ty).ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!("campo proyectado sin Drop C: {:?} ({:?})", place, ty),
                            )
                        })?;
                        self.output
                            .push_str(&format!("    {}(&{});\n", drop, field_path));
                        return Ok(());
                    }
                    return Err(err(
                        &self.source.name,
                        format!("DropOwner proyectado no tiene lowering C: {:?}", place),
                    ));
                }
                let is_temporary = self
                    .value_slots
                    .values()
                    .any(|temporary| *temporary == place.local);
                if is_temporary {
                    let temporary_value = self.value_slots.iter().find_map(|(value, temporary)| {
                        (*temporary == place.local).then_some(*value)
                    });
                    let values_using_local = self.values_using_local(place.local);
                    let consumer = temporary_value.and_then(|temporary| {
                        self.resource
                            .values
                            .iter()
                            .filter(|expression| expression.id.0 > temporary.0)
                            .find(|expression| {
                                matches!(
                                    expression.kind,
                                    crate::resource_ir::ResourceValueOperation::Binary { .. }
                                        | crate::resource_ir::ResourceValueOperation::Index { .. }
                                ) && values_using_local.contains(&expression.id)
                            })
                            .map(|expression| expression.id)
                    });
                    if let Some(consumer) = consumer {
                        if !self.emitted.contains(&consumer) {
                            self.deferred_expression_drops.push((
                                consumer,
                                place.local,
                                ty.clone(),
                            ));
                            return Ok(());
                        }
                    }
                }
                let (local_ty, mode) = self.local_type(place.local)?;
                if local_ty != ty || mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        "DropOwner apunta a un slot que no posee el tipo declarado",
                    ));
                }
                if *ty == Type::String {
                    self.output.push_str(&format!(
                        "    lg_owned_str_drop(&{});\n",
                        local_name(place.local)
                    ));
                } else {
                    let drop = c_owned_drop(ty).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo sin destructor C: {:?}", ty),
                        )
                    })?;
                    self.output
                        .push_str(&format!("    {}(&{});\n", drop, local_name(place.local)));
                }
                Ok(())
            }
            ResourceInstruction {
                kind: ResourceInstructionKind::AssignLocal { local, value },
                ..
            } => {
                let (ty, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) || ty.is_resource() {
                    return Err(err(
                        &self.source.name,
                        "AssignLocal requiere un slot escalar mutable; los propietarios usan AssignOwner",
                    ));
                }
                let value_type = &self.expression(*value)?.ty;
                if value_type != ty {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignLocal cambia el tipo del slot {:?} a {:?}",
                            ty, value_type
                        ),
                    ));
                }
                self.emit_expression(*value)?;
                match ty {
                    Type::Bool | Type::I64 => self.output.push_str(&format!(
                        "    {} = {};
",
                        self.local_access(*local),
                        ssa_name(*value)
                    )),
                    ty if is_option_i64(ty) => self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        ssa_name(*value)
                    )),
                    Type::Unit => {}
                    _ => {
                        return Err(err(
                            &self.source.name,
                            format!("AssignLocal no soportado para {:?}", ty),
                        ))
                    }
                }
                Ok(())
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::AssignOwner {
                        local,
                        value,
                        replaces_owner,
                    },
                ..
            } => {
                let (ty, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignOwner no puede escribir el parámetro read local {} de tipo {:?}",
                            local.0, ty
                        ),
                    ));
                }
                if !ty.is_resource() {
                    if self.expression(*value)?.ty != *ty {
                        return Err(err(
                            &self.source.name,
                            "AssignOwner de valor Copy tiene tipos incompatibles",
                        ));
                    }
                    self.emit_expression(*value)?;
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        ssa_name(*value)
                    ));
                    return Ok(());
                }
                let source = self.owned_expression(*value)?;
                let transfer = format!("transfer_{}", self.next_transfer);
                self.next_transfer += 1;
                if *ty == Type::String {
                    self.output
                        .push_str(&format!("    lg_owned_str {} = {};\n", transfer, source));
                    if *replaces_owner {
                        self.output.push_str(&format!(
                            "    lg_owned_str_drop(&{});\n",
                            local_name(*local)
                        ));
                    }
                    self.output.push_str(&format!(
                        "    {} = lg_owned_str_move(&{});\n",
                        local_name(*local),
                        transfer
                    ));
                } else {
                    let cty = c_owned_type(ty, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            "tipo de AssignOwner sin representación C",
                        )
                    })?;
                    let drop = c_owned_drop(ty).ok_or_else(|| {
                        err(&self.source.name, "tipo de AssignOwner sin destructor C")
                    })?;
                    let move_symbol = c_move_symbol(ty)
                        .ok_or_else(|| err(&self.source.name, "tipo de AssignOwner sin move C"))?;
                    self.output
                        .push_str(&format!("    {} {} = {};\n", cty, transfer, source));
                    if *replaces_owner {
                        self.output
                            .push_str(&format!("    {}(&{});\n", drop, local_name(*local)));
                    }
                    self.output.push_str(&format!(
                        "    {} = {}(&{});\n",
                        local_name(*local),
                        move_symbol,
                        transfer
                    ));
                }
                Ok(())
            }
            _ => unreachable!(),
        }
    }
}
