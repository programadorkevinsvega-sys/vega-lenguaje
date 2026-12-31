use super::c_has_active_state;
use super::c_move_symbol;
use super::err;
use super::ident;
use super::is_external_record_type;
use super::local_name;
use super::map_mangle;
use super::map_types;
use super::map_value_type;
use super::ssa_name;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn view_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if expression.ty != Type::String {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es String", id.0),
            ));
        }
        if let crate::resource_ir::ResourceValueOperation::Index { base, index } = expression.kind {
            let base_type = self.expression(base)?.ty.clone();
            if map_value_type(&base_type) == Some(&Type::String) {
                let (key_type, _) = map_types(&base_type)
                    .ok_or_else(|| err(&self.source.name, "índice Map sin firma concreta"))?;
                let map = self.map_view_expression(base)?;
                let key = if *key_type == Type::String {
                    self.view_expression(index)?
                } else {
                    self.emit_expression(index)?;
                    ssa_name(index)
                };
                let map_name = map_mangle(&base_type)
                    .ok_or_else(|| err(&self.source.name, "Map sin especialización C"))?;
                return Ok(format!(
                    "lg_owned_str_borrow(lg_{}_at({}, {}))",
                    map_name, map, key
                ));
            }
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            let (_, mode) = self.local_type(*local)?;
            if mode == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*local)));
        }
        if matches!(
            &expression.kind,
            crate::resource_ir::ResourceValueOperation::Field { .. }
        ) {
            let (local, fields) = self.local_field_path(id).ok_or_else(|| {
                err(
                    &self.source.name,
                    "vista de campo requiere una proyección local",
                )
            })?;
            let source = format!(
                "{}.{}",
                self.local_access(local),
                fields
                    .iter()
                    .map(|field| format!("f_{}", ident(field)))
                    .collect::<Vec<_>>()
                    .join(".")
            );
            let root_type = self.local_type(local)?.0;
            if is_external_record_type(root_type) {
                return Ok(source);
            }
            return Ok(format!("lg_owned_str_borrow(&{})", source));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id) {
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*slot)));
        }
        Ok(format!("lg_owned_str_borrow(&{})", ssa_name(id)))
    }

    pub(super) fn owned_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if matches!(
            &expression.kind,
            crate::resource_ir::ResourceValueOperation::Field { .. }
        ) {
            let (local, fields) = self.local_field_path(id).ok_or_else(|| {
                err(
                    &self.source.name,
                    "movimiento de campo requiere una proyección local directa",
                )
            })?;
            let source = format!(
                "{}.{}",
                self.local_access(local),
                fields
                    .iter()
                    .map(|field| format!("f_{}", ident(field)))
                    .collect::<Vec<_>>()
                    .join(".")
            );
            let pending = self.pending_moves.get_mut(&local).and_then(|moves| {
                moves
                    .iter()
                    .position(|registered| registered == &source)
                    .map(|index| moves.remove(index))
            });
            if pending.is_none() {
                return Err(err(
                    &self.source.name,
                    format!(
                        "Resource SSA no registró el movimiento del campo {}",
                        source
                    ),
                ));
            }
            if !self.consumed_owned_values.insert(id) {
                return Err(err(
                    &self.source.name,
                    format!(
                        "campo propietario ValueId {} consumido más de una vez",
                        id.0
                    ),
                ));
            }
            let move_symbol = c_move_symbol(&expression.ty).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("campo propietario sin move C: {:?}", expression.ty),
                )
            })?;
            self.output.push_str(&format!(
                "    {} = {}(&{});\n",
                ssa_name(id),
                move_symbol,
                source
            ));
            return Ok(format!("{}(&{})", move_symbol, ssa_name(id)));
        }
        if expression.ty != Type::String {
            let move_symbol = c_move_symbol(&expression.ty).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!(
                        "ValueId {} no tiene move C para su tipo propietario {:?}",
                        id.0, expression.ty
                    ),
                )
            })?;
            if !self.consumed_owned_values.insert(id) {
                return Err(err(
                    &self.source.name,
                    format!("ValueId propietario {} se consume más de una vez", id.0),
                ));
            }
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if !self.emitted.insert(id) {
                    if c_has_active_state(&expression.ty) {
                        self.output.push_str(&format!(
                            "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} ya consumido\");\n",
                            ssa_name(id),
                            self.source.name,
                            id.0
                        ));
                    }
                    return Ok(format!("{move_symbol}(&{})", ssa_name(id)));
                }
                let source = if let Some(pending) = self
                    .pending_moves
                    .get_mut(&local)
                    .and_then(|moves| moves.pop())
                {
                    pending
                } else {
                    if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                        *self.completed_moves.entry(local).or_default() += 1;
                    }
                    local_name(local)
                };
                if c_has_active_state(&expression.ty) {
                    self.output.push_str(&format!(
                        "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                        source, self.source.name, source
                    ));
                }
                self.output.push_str(&format!(
                    "    {} = {}(&{});\n",
                    ssa_name(id),
                    move_symbol,
                    source
                ));
                return Ok(format!("{move_symbol}(&{})", ssa_name(id)));
            }
            self.emit_expression(id)?;
            let source = if let Some(slot) = self.value_slots.get(&id).copied() {
                if let Some(pending) = self
                    .pending_moves
                    .get_mut(&slot)
                    .and_then(|moves| moves.pop())
                {
                    pending
                } else {
                    if self.remaining_move_events.get(&slot).copied().unwrap_or(0) > 0 {
                        *self.completed_moves.entry(slot).or_default() += 1;
                    }
                    local_name(slot)
                }
            } else {
                ssa_name(id)
            };
            return Ok(format!("{}(&{})", move_symbol, source));
        }
        if !self.consumed_owned_values.insert(id) {
            return Err(err(
                &self.source.name,
                format!("ValueId String {} se consume más de una vez", id.0),
            ));
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
            if !self.emitted.insert(id) {
                self.output.push_str(&format!(
                    "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} ya consumido\");\n",
                    ssa_name(id),
                    self.source.name,
                    id.0
                ));
                return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
            }
            let source = if let Some(pending) = self
                .pending_moves
                .get_mut(&local)
                .and_then(|moves| moves.pop())
            {
                pending
            } else {
                if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(local).or_default() += 1;
                }
                local_name(local)
            };
            self.output.push_str(&format!(
                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                source, self.source.name, source
            ));
            self.output.push_str(&format!(
                "    {} = lg_owned_str_move(&{});\n",
                ssa_name(id),
                source
            ));
            return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id).copied() {
            let source = if let Some(pending) = self
                .pending_moves
                .get_mut(&slot)
                .and_then(|moves| moves.pop())
            {
                pending
            } else {
                if self.remaining_move_events.get(&slot).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(slot).or_default() += 1;
                }
                local_name(slot)
            };
            if c_has_active_state(&expression.ty) {
                self.output.push_str(&format!(
                    "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner: slot {} inactivo\");\n",
                    source, source
                ));
            }
            return Ok(format!("lg_owned_str_move(&{})", source));
        }
        self.output.push_str(&format!(
            "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} inactivo\");\n",
            ssa_name(id),
            self.source.name,
            id.0
        ));
        Ok(format!("lg_owned_str_move(&{})", ssa_name(id)))
    }
}
