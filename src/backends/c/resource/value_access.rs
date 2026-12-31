use super::err;
use super::ident;
use super::is_list_i64;
use super::is_list_string;
use super::is_nominal_owned_type;
use super::is_supported_list;
use super::is_supported_map;
use super::local_name;
use super::owned_list_type;
use super::ssa_name;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn local_access(&self, local: crate::verified_ir::LocalId) -> String {
        self.for_struct_bindings
            .get(&local)
            .map(|block| format!("(*for_item_{block})"))
            .unwrap_or_else(|| {
                if self.local_type(local).is_ok_and(|(ty, mode)| {
                    (is_nominal_owned_type(ty)
                        && matches!(mode, Some(ParamMode::Read | ParamMode::Mut)))
                        || (matches!(ty, Type::Bool | Type::I64) && mode == Some(ParamMode::Mut))
                }) {
                    format!("(*{})", local_name(local))
                } else {
                    local_name(local)
                }
            })
    }

    pub(super) fn nominal_read_argument(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if !is_nominal_owned_type(&expression.ty) {
            return Err(err(
                &self.source.name,
                "vista nominal requiere un tipo nominal propietario",
            ));
        }
        match &expression.kind {
            crate::resource_ir::ResourceValueOperation::Local(local) => {
                let (_, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) {
                    Ok(local_name(*local))
                } else {
                    Ok(format!("&{}", local_name(*local)))
                }
            }
            crate::resource_ir::ResourceValueOperation::Field { .. } => {
                let (local, fields) = self.local_field_path(id).ok_or_else(|| {
                    err(&self.source.name, "vista de campo nominal sin origen local")
                })?;
                let access = self.local_access(local);
                let path = fields
                    .iter()
                    .map(|field| format!(".f_{}", ident(field)))
                    .collect::<String>();
                Ok(format!("&{}{}", access, path))
            }
            _ => {
                self.emit_expression(id)?;
                Ok(self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(|slot| format!("&{}", local_name(slot)))
                    .unwrap_or_else(|| format!("&{}", ssa_name(id))))
            }
        }
    }

    pub(super) fn local_field_path(
        &self,
        id: ValueId,
    ) -> Option<(crate::verified_ir::LocalId, Vec<String>)> {
        let expression = self.resource.values.get(id.0 as usize)?;
        if expression.id != id {
            return None;
        }
        match &expression.kind {
            crate::resource_ir::ResourceValueOperation::Local(local) => Some((*local, Vec::new())),
            crate::resource_ir::ResourceValueOperation::Field { base, name } => {
                let (local, mut fields) = self.local_field_path(*base)?;
                fields.push(name.clone());
                Some((local, fields))
            }
            _ => None,
        }
    }

    pub(super) fn expression(&self, id: ValueId) -> Result<&'a crate::resource_ir::ResourceValue> {
        self.expressions
            .get(&id)
            .copied()
            .ok_or_else(|| err(&self.source.name, format!("ValueId {} inexistente", id.0)))
    }

    pub(super) fn local_type(
        &self,
        local: crate::verified_ir::LocalId,
    ) -> Result<(&'a Type, Option<ParamMode>)> {
        self.resource
            .locals
            .get(local.0 as usize)
            .filter(|entry| entry.0 == local)
            .map(|entry| (&entry.1, entry.2))
            .ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("LocalId {} inexistente", local.0),
                )
            })
    }

    pub(super) fn owner_for(
        &self,
        value: ValueId,
        ty: &Type,
    ) -> Result<crate::owner_model::OwnerId> {
        self.resource
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value && &binding.ty == ty)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("ValueId {} no conserva OwnerId para {:?}", value.0, ty),
                )
            })
    }

    pub(super) fn list_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_supported_list(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es una List admitida", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    pub(super) fn list_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            let (_, mode) = self.local_type(*local)?;
            if mode == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
        }
        let owned = owned_list_type(&expression.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin representación propietaria: {:?}", expression.ty),
            )
        })?;
        Ok(format!("{}_borrow(&{})", owned, self.list_source(value)?))
    }

    pub(super) fn list_mut_expression(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Err(err(
                    &self.source.name,
                    "no se puede mutar un parámetro List[Int] read",
                ));
            }
        }
        let owned = owned_list_type(&expression.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin representación propietaria: {:?}", expression.ty),
            )
        })?;
        Ok(format!("{}_mut(&{})", owned, self.list_source(value)?))
    }

    pub(super) fn list_string_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_list_string(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es List[String]", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    pub(super) fn list_string_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
        }
        Ok(format!(
            "lg_owned_list_owned_str_borrow(&{})",
            self.list_string_source(value)?
        ))
    }

    pub(super) fn generic_list_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        let ty = &expression.ty;
        if !is_supported_list(ty) || is_list_i64(ty) || is_list_string(ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es una List auxiliar admitida", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        if let Some(local) = local {
            if self.local_type(local)?.1 == Some(ParamMode::Read) {
                return Ok(local_name(local));
            }
        }
        let source = local.map(local_name).unwrap_or_else(|| ssa_name(value));
        let owned = owned_list_type(ty).expect("supported auxiliary List has an owned type");
        Ok(format!("{owned}_borrow(&{source})"))
    }

    pub(super) fn map_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_supported_map(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es un Map admitido", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    pub(super) fn map_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        let source = self.map_source(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Ok(source);
            }
        }
        Ok(format!("{}.value", source))
    }

    pub(super) fn map_mut_expression(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Err(err(
                    &self.source.name,
                    "no se puede mutar un parámetro Map read",
                ));
            }
        }
        Ok(format!("&{}.value", self.map_source(value)?))
    }
}
