use super::c_move_symbol;
use super::c_owned_drop;
use super::c_owned_type;
use super::err;
use super::is_error_type;
use super::is_nominal_owned_type;
use super::option_payload_type;
use super::result_types;
use super::type_mangle;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_propagate_terminator(
        &mut self,
        block_id: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        let Term::Propagate {
            operand,
            result,
            error_conversion,
        } = terminator
        else {
            return Err(err(
                &self.source.name,
                "emisor recibió un terminador distinto de Propagate",
            ));
        };

        let operand_type = self.expression(*operand)?.ty.clone();
        if option_payload_type(&operand_type) == Some(&Type::I64)
            && option_payload_type(&self.resource.owner_model.return_type) == Some(&Type::I64)
        {
            self.output
                .push_str("    return (lg_option_i64){ .is_some = false, .value = 0 };\n");
            return Ok(());
        }
        let (_, error_type) = result_types(&operand_type).ok_or_else(|| {
            err(
                &self.source.name,
                "propagación requiere Result soportado en C",
            )
        })?;
        let (_, return_error) =
            result_types(&self.resource.owner_model.return_type).ok_or_else(|| {
                err(
                    &self.source.name,
                    "la función que propaga debe retornar Result",
                )
            })?;
        let result_drop = c_owned_drop(&operand_type)
            .ok_or_else(|| err(&self.source.name, "Result sin Drop C"))?;
        let conversion = error_conversion.as_ref().filter(|conversion| {
            conversion.source == *error_type && conversion.destination == *return_error
        });
        if error_type != return_error && conversion.is_none() {
            return Err(err(
                &self.source.name,
                "la propagación Result requiere un From verificado para estos tipos de error",
            ));
        }
        let error_c_type = c_owned_type(return_error, None)
            .ok_or_else(|| err(&self.source.name, "payload Err sin representación C"))?;
        let error_move = c_move_symbol(error_type);
        let predecessors = self
            .resource
            .blocks
            .iter()
            .filter(|block| {
                matches!(
                    &block.terminator,
                    Term::Try {
                        operand: source,
                        result: try_value,
                        ..
                    } if source == operand && try_value == result
                )
            })
            .collect::<Vec<_>>();
        if predecessors.len() != 1 {
            return Err(err(
                &self.source.name,
                "Propagate requiere exactamente un Try productor del mismo ValueId",
            ));
        }
        let temporary = format!("try_result_{}", predecessors[0].id);
        let result_name = type_mangle(&self.resource.owner_model.return_type)
            .ok_or_else(|| err(&self.source.name, "retorno Result sin nombre C"))?;
        self.output.push_str(&format!(
            "    if ({}.ok) lg_panic(\"propagación desde Result::Ok\");\n",
            temporary
        ));
        let source_error_value = if error_type.is_resource() {
            let move_symbol =
                error_move.ok_or_else(|| err(&self.source.name, "payload Err sin move C"))?;
            if conversion
                .as_ref()
                .is_some_and(|conversion| conversion.parameter_mode == ParamMode::Read)
            {
                format!("{}.as.err_v", temporary)
            } else {
                format!("{}(&{}.as.err_v)", move_symbol, temporary)
            }
        } else {
            format!("{}.as.err_v", temporary)
        };
        let error_value = if let Some(conversion) = conversion {
            let symbol = self
                .symbols
                .get(&conversion.function)
                .ok_or_else(|| err(&self.source.name, "From verificado sin símbolo C"))?;
            let argument = match conversion.parameter_mode {
                ParamMode::Own => source_error_value.clone(),
                ParamMode::Read if is_nominal_owned_type(error_type) => {
                    format!("&{}.as.err_v", temporary)
                }
                ParamMode::Read if *error_type == Type::String => {
                    format!("lg_owned_str_borrow(&{}.as.err_v)", temporary)
                }
                ParamMode::Read => source_error_value.clone(),
                ParamMode::Mut => {
                    return Err(err(
                        &self.source.name,
                        "From no puede requerir un error mut prestado",
                    ))
                }
            };
            format!("{}({})", symbol, argument)
        } else {
            source_error_value
        };
        let propagated = format!("propagated_error_{}", block_id);
        if self.source.name == "main"
            && result_types(&self.resource.owner_model.return_type)
                .is_some_and(|(ok, error)| *ok == Type::Unit && is_error_type(error))
        {
            self.output.push_str(&format!(
                        "    {} {} = {};\n    {}(&{});\n    lg_print_str({}.msg);\n    lg_drop_Error(&{});\n    return 1;\n",
                        error_c_type,
                        propagated,
                        error_value,
                        result_drop,
                        temporary,
                        propagated,
                        propagated
                    ));
        } else {
            self.output.push_str(&format!(
                        "    {} {} = {};\n    {}(&{});\n    return (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                        error_c_type,
                        propagated,
                        error_value,
                        result_drop,
                        temporary,
                        result_name,
                        propagated
                    ));
        }
        Ok(())
    }
}
