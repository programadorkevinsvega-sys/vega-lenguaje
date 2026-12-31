use super::c_move_symbol;
use super::err;
use super::ident;
use super::is_nominal_owned_type;
use super::ssa_name;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_field_expression(
        &mut self,
        id: ValueId,
        result_type: &Type,
        access: crate::resource_ir::ResourceAccess,
    ) -> Result<()> {
        let (local, fields) = self.local_field_path(id).ok_or_else(|| {
            err(
                &self.source.name,
                "lectura de campo requiere una proyección local",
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
        match *result_type {
            Type::Bool | Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {};\n", ssa_name(id), source))
            }
            Type::String if access == crate::resource_ir::ResourceAccess::Read => {}
            Type::Vega {
                ownership: crate::verified_ir::ValueOwnership::Owned,
                ..
            } if access == crate::resource_ir::ResourceAccess::Read
                && is_nominal_owned_type(result_type) =>
            {
                // Intermediate struct projections are addressed directly through
                // local_field_path by their eventual field read or move.
            }
            _ if access == crate::resource_ir::ResourceAccess::Own
                && c_move_symbol(result_type).is_some() =>
            {
                // owned_expression emits the transfer when the verified owner consumes it.
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!("lectura de campo no soportada: {:?}", result_type),
                ))
            }
        }
        Ok(())
    }
}
