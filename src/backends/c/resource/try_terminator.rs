use super::c_move_symbol;
use super::c_owned_drop;
use super::err;
use super::local_name;
use super::option_payload_type;
use super::result_types;
use super::ssa_name;
use super::FunctionEmitter;
use super::Result;
use super::Type;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_try_terminator(
        &mut self,
        block_id: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        let Term::Try {
            operand,
            result: try_value,
            success,
            error,
            error_conversion,
        } = terminator
        else {
            return Err(err(
                &self.source.name,
                "emisor recibió un terminador distinto de Try",
            ));
        };

        let operand_type = self.expression(*operand)?.ty.clone();
        if let Some(payload) =
            option_payload_type(&operand_type).filter(|payload| **payload == Type::I64)
        {
            if option_payload_type(&self.resource.owner_model.return_type) != Some(payload) {
                return Err(err(
                    &self.source.name,
                    "? de Option[Int] requiere retorno Option[Int]",
                ));
            }
            self.emit_expression(*operand)?;
            let source = match &self.expression(*operand)?.kind {
                crate::resource_ir::ResourceValueOperation::Local(local)
                    if self.expression(*operand)?.access
                        != crate::resource_ir::ResourceAccess::Own =>
                {
                    local_name(*local)
                }
                _ => ssa_name(*operand),
            };
            self.output.push_str(&format!(
                "    if (!{}.is_some) goto vega_block_{};\n",
                source, error
            ));
            let destination = self
                .value_slots
                .get(try_value)
                .copied()
                .map(local_name)
                .unwrap_or_else(|| ssa_name(*try_value));
            self.output.push_str(&format!(
                "    {} = {}.value;\n    goto vega_block_{};\n",
                destination, source, success
            ));
            self.emitted.insert(*try_value);
            return Ok(());
        }
        let (ok_type, error_type) = result_types(&operand_type).ok_or_else(|| {
            err(
                &self.source.name,
                "el operador ? requiere Result soportado en C",
            )
        })?;
        let (_, return_error) =
            result_types(&self.resource.owner_model.return_type).ok_or_else(|| {
                err(
                    &self.source.name,
                    "la función debe retornar Result para usar ?",
                )
            })?;
        let conversion = error_conversion.as_ref().filter(|conversion| {
            conversion.source == *error_type && conversion.destination == *return_error
        });
        if error_type != return_error && conversion.is_none() {
            return Err(err(
                &self.source.name,
                "la propagación Result requiere un From resuelto y verificado",
            ));
        }
        let result_drop = c_owned_drop(&operand_type)
            .ok_or_else(|| err(&self.source.name, "Result sin Drop C"))?;
        let moved = self.owned_expression(*operand)?;
        let temporary = format!("try_result_{}", block_id);
        self.output.push_str(&format!(
            "    {} = {};\n    if (!{}.ok) goto vega_block_{};\n",
            temporary, moved, temporary, error
        ));
        let destination = self
            .value_slots
            .get(try_value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*try_value));
        if ok_type.is_resource() {
            let move_symbol = c_move_symbol(ok_type)
                .ok_or_else(|| err(&self.source.name, "payload Ok sin move C"))?;
            self.output.push_str(&format!(
                "    {} = {}(&{}.as.ok_v);\n",
                destination, move_symbol, temporary
            ));
        } else {
            self.output
                .push_str(&format!("    {} = {}.as.ok_v;\n", destination, temporary));
        }
        self.output.push_str(&format!(
            "    {}(&{});\n    goto vega_block_{};\n",
            result_drop, temporary, success
        ));
        self.emitted.insert(*try_value);
        Ok(())
    }
}
