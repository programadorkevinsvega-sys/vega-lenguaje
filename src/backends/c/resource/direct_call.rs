use super::err;
use super::ident;
use super::is_list_i64;
use super::is_list_string;
use super::is_nominal_owned_type;
use super::is_supported_map;
use super::is_supported_option;
use super::is_supported_result;
use super::local_name;
use super::ssa_name;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_direct_function_call(
        &mut self,
        id: ValueId,
        ty: &Type,
        name: String,
        arguments: Vec<ValueId>,
    ) -> Result<()> {
        let callee = self.functions.get(&name).ok_or_else(|| {
            err(
                &self.source.name,
                format!("llamada sin cuerpo Vega verificable: {}", name),
            )
        })?;
        let symbol = self
            .symbols
            .get(&name)
            .ok_or_else(|| err(&self.source.name, format!("símbolo ausente para {}", name)))?;
        if arguments.len() != callee.params.len() {
            return Err(err(
                &self.source.name,
                format!("aridad no coincide para {}", name),
            ));
        }
        let mut args = Vec::new();
        for (index, argument) in arguments.iter().enumerate() {
            let mode = callee.params[index].mode;
            let arg_ty = &self.expression(*argument)?.ty;
            if *arg_ty == Type::String {
                args.push(match mode {
                    ParamMode::Own => self.owned_expression(*argument)?,
                    ParamMode::Read => self.view_expression(*argument)?,
                    ParamMode::Mut => {
                        return Err(err(&self.source.name, "parámetro String mut no soportado"))
                    }
                });
            } else if is_list_i64(arg_ty) {
                args.push(match mode {
                    ParamMode::Own => self.owned_expression(*argument)?,
                    ParamMode::Read => self.list_view_expression(*argument)?,
                    ParamMode::Mut => {
                        return Err(err(
                            &self.source.name,
                            "parámetro List[Int] mut no soportado",
                        ))
                    }
                });
            } else if is_supported_map(arg_ty) {
                args.push(match mode {
                    ParamMode::Own => self.owned_expression(*argument)?,
                    ParamMode::Read => self.map_view_expression(*argument)?,
                    ParamMode::Mut => {
                        return Err(err(
                            &self.source.name,
                            "parámetro Map[Int, Int] mut no soportado",
                        ))
                    }
                });
            } else if is_list_string(arg_ty) {
                match mode {
                    ParamMode::Own => args.push(self.owned_expression(*argument)?),
                    ParamMode::Read => args.push(self.list_string_view_expression(*argument)?),
                    ParamMode::Mut => {
                        return Err(err(
                            &self.source.name,
                            "parámetro List[String] mut no soportado",
                        ))
                    }
                }
            } else if is_supported_result(arg_ty) {
                if mode != ParamMode::Own {
                    return Err(err(
                        &self.source.name,
                        "Result propietario requiere transferencia own entre funciones",
                    ));
                }
                args.push(self.owned_expression(*argument)?);
            } else if is_nominal_owned_type(arg_ty) && mode == ParamMode::Mut {
                let (local, fields) = self.local_field_path(*argument).ok_or_else(|| {
                    err(
                        &self.source.name,
                        "argumento mut nominal requiere un lugar local verificado",
                    )
                })?;
                let place = format!(
                    "{}{}",
                    self.local_access(local),
                    fields
                        .iter()
                        .map(|field| format!(".f_{}", ident(field)))
                        .collect::<String>()
                );
                args.push(format!("&({})", place));
            } else if is_nominal_owned_type(arg_ty) {
                match mode {
                    ParamMode::Own => args.push(self.owned_expression(*argument)?),
                    ParamMode::Read => args.push(self.nominal_read_argument(*argument)?),
                    ParamMode::Mut => {
                        return Err(err(
                            &self.source.name,
                            "llamada mut nominal sin lowering C verificado",
                        ))
                    }
                }
            } else if mode == ParamMode::Mut && matches!(arg_ty, Type::Bool | Type::I64) {
                let (local, fields) = self.local_field_path(*argument).ok_or_else(|| {
                    err(
                        &self.source.name,
                        "argumento mut escalar requiere un lugar local verificable",
                    )
                })?;
                let place = format!(
                    "{}{}",
                    self.local_access(local),
                    fields
                        .iter()
                        .map(|field| format!(".f_{}", ident(field)))
                        .collect::<String>()
                );
                args.push(format!("&({})", place));
            } else {
                self.emit_expression(*argument)?;
                args.push(ssa_name(*argument));
            }
        }
        let invocation = format!("{}({})", symbol, args.join(", "));
        match ty {
            Type::String => {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
            ty if is_list_i64(ty) => {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
            ty if is_supported_map(ty) => {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
            ty if is_supported_result(ty) => {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
            ty if is_supported_option(ty) => {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
            ty if is_nominal_owned_type(ty) => {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
            Type::Unit => self.output.push_str(&format!("    {};\n", invocation)),
            Type::Bool => {
                self.output
                    .push_str(&format!("    {} = {};\n", ssa_name(id), invocation))
            }
            Type::I64 => self
                .output
                .push_str(&format!("    {} = {};\n", ssa_name(id), invocation)),
            other => {
                return Err(err(
                    &self.source.name,
                    format!("retorno de llamada no soportado: {:?}", other),
                ))
            }
        }
        Ok(())
    }
}
