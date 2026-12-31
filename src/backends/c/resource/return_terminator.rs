use super::err;
use super::is_error_type;
use super::result_types;
use super::type_mangle;
use super::FunctionEmitter;
use super::Result;
use super::Type;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_return_terminator(
        &mut self,
        block_id: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        match terminator {
            Term::Return(Some(value))
                if self.source.name == "main"
                    && result_types(&self.resource.owner_model.return_type)
                        .is_some_and(|(ok, error)| *ok == Type::Unit && is_error_type(error)) =>
            {
                let result_name = type_mangle(&self.resource.owner_model.return_type)
                    .ok_or_else(|| err(&self.source.name, "main Result sin tipo C"))?;
                let returned = self.owned_expression(*value)?;
                self.emit_deferred_return_drops()?;
                let result = format!("main_result_{}", block_id);
                self.output.push_str(&format!(
                    "    lg_{} {} = {};\n    if (!{}.ok) {{ lg_print_str({}.as.err_v.msg); lg_drop_{}(&{}); return 1; }}\n    lg_drop_{}(&{});\n    return 0;\n",
                    result_name,
                    result,
                    returned,
                    result,
                    result,
                    result_name,
                    result,
                    result_name,
                    result
                ));
            }
            Term::Return(Some(value)) if self.resource.owner_model.return_type.is_resource() => {
                let returned = self.owned_expression(*value)?;
                self.emit_deferred_return_drops()?;
                self.output.push_str(&format!("    return {};\n", returned));
            }
            Term::Return(Some(value)) if self.resource.owner_model.return_type == Type::Unit => {
                self.emit_expression(*value)?;
                self.emit_deferred_return_drops()?;
                self.output.push_str("    return 0;\n");
            }
            Term::Return(Some(value)) => {
                self.emit_expression(*value)?;
                self.emit_deferred_return_drops()?;
                self.output
                    .push_str(&format!("    return ssa_{};\n", value.0));
            }
            Term::Return(None) if self.resource.owner_model.return_type == Type::Unit => {
                self.output.push_str("    return 0;\n");
            }
            Term::Return(None) => {
                return Err(err(
                    &self.source.name,
                    "retorno vacío en función con tipo de retorno no Unit",
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    "emisor recibió un terminador distinto de Return",
                ))
            }
        }
        Ok(())
    }
}
