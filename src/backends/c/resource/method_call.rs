use super::err;
use super::external_method_name;
use super::external_symbol;
use super::ident;
use super::is_error_type;
use super::is_list_i64;
use super::is_list_string;
use super::is_nominal_owned_type;
use super::is_option_i64;
use super::is_supported_list;
use super::local_name;
use super::option_payload_type;
use super::result_types;
use super::ssa_name;
use super::type_mangle;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_method_call_expression(
        &mut self,
        id: ValueId,
        result_type: &Type,
        call: crate::resource_ir::ResourceValueOperation,
    ) -> Result<()> {
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments,
            receiver_mode,
            argument_modes,
            expected_argument_types,
        } = call
        else {
            return Err(err(
                &self.source.name,
                "emisor recibió una operación distinta de llamada de método",
            ));
        };
        let receiver_type = self.expression(receiver)?.ty.clone();
        let external_method = external_method_name(self.external_calls, &receiver_type, &name);
        let user_method = match &receiver_type {
            Type::Vega { head, .. } => {
                let method_name = format!("{}.{}", head, name);
                self.functions
                    .contains_key(&method_name)
                    .then_some(method_name)
            }
            _ => None,
        };
        let is_net_method = match (&receiver_type, name.as_str()) {
            (Type::Vega { head, .. }, "accept") => head == "Listener",
            (Type::Vega { head, .. }, "read_request" | "respond") => head == "Conn",
            _ => false,
        };
        if is_net_method {
            if receiver_mode != Some(ParamMode::Mut) {
                return Err(err(
                    &self.source.name,
                    "métodos net de estado requieren self mut verificado",
                ));
            }
            self.emit_net_method(id, receiver, &name, &arguments)?;
        } else if let Some(external_name) = external_method {
            let receiver_mode = receiver_mode.ok_or_else(|| {
                err(
                    &self.source.name,
                    "método externo sin modo de receptor verificado",
                )
            })?;
            if !is_nominal_owned_type(&receiver_type)
                || arguments.len() != argument_modes.len()
                || arguments.len() != expected_argument_types.len()
            {
                return Err(err(
                    &self.source.name,
                    "firma de método externo no coincide con el handle opaco",
                ));
            }
            let receiver_argument = match receiver_mode {
                ParamMode::Own => self.owned_expression(receiver)?,
                ParamMode::Mut => {
                    let crate::resource_ir::ResourceValueOperation::Local(local) =
                        self.expression(receiver)?.kind
                    else {
                        return Err(err(
                            &self.source.name,
                            "receptor mut externo requiere handle local",
                        ));
                    };
                    format!("&{}", local_name(local))
                }
                ParamMode::Read => match self.expression(receiver)?.kind {
                    crate::resource_ir::ResourceValueOperation::Local(local) => local_name(local),
                    _ => {
                        self.emit_expression(receiver)?;
                        ssa_name(receiver)
                    }
                },
            };
            let mut call_args = vec![receiver_argument];
            for ((argument, expected), mode) in arguments
                .iter()
                .zip(expected_argument_types.iter())
                .zip(argument_modes.iter())
            {
                let actual = &self.expression(*argument)?.ty;
                if actual != expected {
                    return Err(err(
                        &self.source.name,
                        "argumento de método externo incompatible con firma verificada",
                    ));
                }
                let c_argument = match mode {
                    ParamMode::Own
                        if actual.is_resource()
                            || matches!(
                                actual,
                                Type::String
                                    | Type::Vega {
                                        ownership: crate::verified_ir::ValueOwnership::Owned,
                                        ..
                                    }
                            ) =>
                    {
                        self.owned_expression(*argument)?
                    }
                    ParamMode::Read if *actual == Type::String => {
                        let view = format!("ffi_view_{}", argument.0);
                        let source = self.view_expression(*argument)?;
                        self.output
                            .push_str(&format!("    lg_str {} = {};\n", view, source));
                        format!(
                            "(lg_str_view){{ .ptr = {}.ptr, .len = {}.len }}",
                            view, view
                        )
                    }
                    ParamMode::Mut => {
                        let (local, fields) =
                            self.local_field_path(*argument).ok_or_else(|| {
                                err(
                                    &self.source.name,
                                    "argumento mut externo requiere lugar local",
                                )
                            })?;
                        format!(
                            "&({}{})",
                            self.local_access(local),
                            fields
                                .iter()
                                .map(|field| format!(".f_{}", ident(field)))
                                .collect::<String>()
                        )
                    }
                    _ => {
                        self.emit_expression(*argument)?;
                        ssa_name(*argument)
                    }
                };
                call_args.push(c_argument);
            }
            let invocation = format!(
                "{}({})",
                external_symbol(&external_name),
                call_args.join(", ")
            );
            if *result_type == Type::Unit {
                self.output.push_str(&format!("    {} ;\n", invocation));
            } else {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
        } else if let Some(method_name) = user_method {
            let function = self
                .functions
                .get(&method_name)
                .ok_or_else(|| err(&self.source.name, "método concreto ausente"))?;
            let symbol = self
                .symbols
                .get(&method_name)
                .ok_or_else(|| err(&self.source.name, "símbolo de método concreto ausente"))?;
            if function.params.len() != arguments.len() + 1 {
                return Err(err(
                    &self.source.name,
                    format!("aridad no coincide para {}", method_name),
                ));
            }
            let mut call_args = Vec::with_capacity(arguments.len() + 1);
            call_args.push(
                match function.params.first().map(|parameter| parameter.mode) {
                    Some(ParamMode::Own) if is_nominal_owned_type(&receiver_type) => {
                        self.owned_expression(receiver)?
                    }
                    Some(ParamMode::Read) if is_nominal_owned_type(&receiver_type) => {
                        self.nominal_read_argument(receiver)?
                    }
                    _ => {
                        self.emit_expression(receiver)?;
                        ssa_name(receiver)
                    }
                },
            );
            for argument in arguments {
                self.emit_expression(argument)?;
                call_args.push(ssa_name(argument));
            }
            let invocation = format!("{}({})", symbol, call_args.join(", "));
            if *result_type == Type::Unit {
                self.output.push_str(&format!("    {};\n", invocation));
            } else {
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output
                    .push_str(&format!("    {} = {};\n", destination, invocation));
            }
        } else if receiver_type == Type::String && name == "len" && arguments.is_empty() {
            if *result_type != Type::I64 {
                return Err(err(&self.source.name, "String.len() debe retornar Int"));
            }
            let view = self.view_expression(receiver)?;
            self.output
                .push_str(&format!("    {} = {}.len;\n", ssa_name(id), view));
        } else if name == "to_int"
            && (receiver_type == Type::String
                || matches!(&receiver_type, Type::Vega { head, .. } if head == "str"))
        {
            if !arguments.is_empty()
                || !matches!(result_types(result_type), Some((Type::I64, error)) if is_error_type(error))
            {
                return Err(err(
                    &self.source.name,
                    "to_int requiere cero argumentos y retorna Result[Int, Error]",
                ));
            }
            let result_name = type_mangle(result_type)
                .ok_or_else(|| err(&self.source.name, "Result de to_int sin tipo C"))?;
            let destination = self
                .value_slots
                .get(&id)
                .copied()
                .map(local_name)
                .unwrap_or_else(|| ssa_name(id));
            let text = self.view_expression(receiver)?;
            self.output.push_str(&format!(
                            "    {{ int64_t parsed_{} = 0; lg_Error parse_error_{} = {{0}}; if (lg_str_to_int({}, &parsed_{}, &parse_error_{})) {{ {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = parsed_{} }} }}; }} else {{ {} = (lg_{}){{ .ok = false, .as = {{ .err_v = parse_error_{} }} }}; }} }}\n",
                            id.0, id.0, text, id.0, id.0, destination, result_name, id.0,
                            destination, result_name, id.0
                        ));
        } else if result_types(&receiver_type).is_some() {
            self.emit_result_method(id, receiver, &name, &arguments, result_type)?;
        } else if is_option_i64(&self.expression(receiver)?.ty) {
            self.emit_option_i64_method(id, receiver, &name, &arguments, result_type)?;
        } else if option_payload_type(&self.expression(receiver)?.ty).is_some() {
            self.emit_owned_option_method(id, receiver, &name, &arguments, result_type)?;
        } else if is_list_string(&self.expression(receiver)?.ty) {
            self.emit_list_string_method(id, receiver, &name, &arguments, result_type)?;
        } else if is_supported_list(&self.expression(receiver)?.ty)
            && !is_list_i64(&self.expression(receiver)?.ty)
            && !is_list_string(&self.expression(receiver)?.ty)
        {
            self.emit_generic_list_method(id, receiver, &name, &arguments, result_type)?;
        } else {
            self.emit_list_method(id, receiver, &name, &arguments, result_type)?;
        }
        Ok(())
    }
}
