use super::c_has_active_state;
use super::c_move_symbol;
use super::err;
use super::is_option_i64;
use super::is_supported_option;
use super::local_name;
use super::ssa_name;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_local_expression(
        &mut self,
        id: ValueId,
        local: crate::verified_ir::LocalId,
        access: crate::resource_ir::ResourceAccess,
    ) -> Result<()> {
        let (ty, mode) = self.local_type(local)?;
        match ty {
            Type::String if access == crate::resource_ir::ResourceAccess::Own => {
                if mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        "no se puede mover un parámetro String read",
                    ));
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
                if c_has_active_state(ty) {
                    self.output.push_str(&format!(
                                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                                source, self.source.name, source
                            ));
                }
                self.output.push_str(&format!(
                    "    {} = lg_owned_str_move(&{});\n",
                    ssa_name(id),
                    source
                ));
            }
            Type::String => return Ok(()),
            Type::Resource(_)
            | Type::Vega {
                ownership: crate::verified_ir::ValueOwnership::Owned,
                ..
            } if access == crate::resource_ir::ResourceAccess::Own => {
                if mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        "no se puede mover un parámetro read",
                    ));
                }
                let move_symbol = c_move_symbol(ty).ok_or_else(|| {
                    err(
                        &self.source.name,
                        format!("tipo propietario sin move C: {:?}", ty),
                    )
                })?;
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
                    "    {} = {}(&{});\n",
                    ssa_name(id),
                    move_symbol,
                    source
                ));
            }
            Type::Resource(_)
            | Type::Vega {
                ownership: crate::verified_ir::ValueOwnership::Owned,
                ..
            } => return Ok(()),
            Type::Bool => self.output.push_str(&format!(
                "    {} = {};\n",
                ssa_name(id),
                self.local_access(local)
            )),
            Type::I64 => self.output.push_str(&format!(
                "    {} = {};\n",
                ssa_name(id),
                self.local_access(local)
            )),
            ty if is_option_i64(ty) => {
                self.output
                    .push_str(&format!("    {} = {};\n", ssa_name(id), local_name(local)))
            }
            ty if is_supported_option(ty) => {
                self.output
                    .push_str(&format!("    {} = {};\n", ssa_name(id), local_name(local)))
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!("lectura de local no soportada: {:?}", ty),
                ))
            }
        }
        Ok(())
    }
}
