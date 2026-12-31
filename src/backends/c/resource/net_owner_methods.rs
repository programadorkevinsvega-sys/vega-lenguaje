use super::err;
use super::is_error_type;
use super::is_supported_option;
use super::local_name;
use super::option_payload_type;
use super::option_type_name;
use super::result_types;
use super::ssa_name;
use super::type_mangle;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_net_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
    ) -> Result<()> {
        let receiver_type = self.expression(receiver)?.ty.clone();
        let return_type = self.expression(call)?.ty.clone();
        let receiver_name = match self.expression(receiver)?.kind {
            crate::resource_ir::ResourceValueOperation::Local(local) => self.local_access(local),
            _ => {
                return Err(err(
                    &self.source.name,
                    "receptor net requiere handle local verificado",
                ))
            }
        };
        let destination = self
            .value_slots
            .get(&call)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(call));
        let result_name = type_mangle(&return_type)
            .ok_or_else(|| err(&self.source.name, "retorno net sin representación Result C"))?;
        let error_name = format!("net_error_{}", call.0);
        match (receiver_type, name, arguments.len()) {
            (Type::Vega { ref head, .. }, "accept", 0) if head == "Listener" => {
                let valid = matches!(result_types(&return_type), Some((ok, error))
                    if matches!(ok, Type::Vega { head, .. } if head == "Conn") && is_error_type(error));
                if !valid {
                    return Err(err(
                        &self.source.name,
                        "Listener.accept no coincide con el contrato verificado",
                    ));
                }
                self.output.push_str(&format!(
                    "    lg_Conn net_conn_{} = {{ .fd = -1 }}; lg_Error {} = {{0}};\n    if (lg_net_accept({}, &net_conn_{}, &{})) {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = net_conn_{} }} }}; else {} = (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                    call.0, error_name, receiver_name, call.0, error_name,
                    destination, result_name, call.0,
                    destination, result_name, error_name
                ));
            }
            (Type::Vega { ref head, .. }, "read_request", 0) if head == "Conn" => {
                let valid = matches!(result_types(&return_type), Some((ok, error))
                    if matches!(ok, Type::Vega { head, .. } if head == "Request") && is_error_type(error));
                if !valid {
                    return Err(err(
                        &self.source.name,
                        "Conn.read_request no coincide con el contrato verificado",
                    ));
                }
                self.output.push_str(&format!(
                    "    lg_str net_method_{4} = {{0}}, net_path_{4} = {{0}}, net_headers_{4} = {{0}}, net_body_{4} = {{0}}; lg_Error {1} = {{0}};\n    if (lg_net_read_request({0}, &net_method_{4}, &net_path_{4}, &net_headers_{4}, &net_body_{4}, &{1})) {2} = (lg_{3}){{ .ok = true, .as = {{ .ok_v = (lg_Request){{ .f_method = lg_owned_str_from_runtime(net_method_{4}), .f_path = lg_owned_str_from_runtime(net_path_{4}), .f_headers = lg_owned_str_from_runtime(net_headers_{4}), .f_body = lg_owned_str_from_runtime(net_body_{4}) }} }} }}; else {2} = (lg_{3}){{ .ok = false, .as = {{ .err_v = {1} }} }};\n",
                    receiver_name, error_name, destination, result_name, call.0
                ));
            }
            (Type::Vega { ref head, .. }, "respond", 2) if head == "Conn" => {
                if arguments.len() != 2
                    || self.expression(arguments[0])?.ty != Type::I64
                    || self.expression(arguments[1])?.ty != Type::String
                    || !matches!(result_types(&return_type), Some((Type::Unit, error)) if is_error_type(error))
                {
                    return Err(err(
                        &self.source.name,
                        "Conn.respond no coincide con el contrato verificado",
                    ));
                }
                self.emit_expression(arguments[0])?;
                let body = self.view_expression(arguments[1])?;
                self.output.push_str(&format!(
                    "    lg_Error {} = {{0}}; if (lg_net_respond({}, ssa_{}, {}, &{})) {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = 0 }} }}; else {} = (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                    error_name, receiver_name, arguments[0].0, body, error_name,
                    destination, result_name, destination, result_name, error_name
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!("operación net no soportada: {}", name),
                ))
            }
        }
        Ok(())
    }

    pub(super) fn emit_owned_option_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        let option = self.expression(receiver)?.clone();
        let payload = option_payload_type(&option.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("ValueId {} no es Option", receiver.0),
            )
        })?;
        if *payload == Type::I64 || !is_supported_option(&option.ty) || !arguments.is_empty() {
            return Err(err(
                &self.source.name,
                format!("Option<{payload:?}>.{name} no soportado"),
            ));
        }
        self.emit_expression(receiver)?;
        let source = if let crate::resource_ir::ResourceValueOperation::Local(local) = option.kind {
            if option.access == crate::resource_ir::ResourceAccess::Own {
                ssa_name(receiver)
            } else {
                local_name(local)
            }
        } else {
            self.value_slots
                .get(&receiver)
                .copied()
                .map(local_name)
                .unwrap_or_else(|| ssa_name(receiver))
        };
        match name {
            "is_some" if *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = {}.is_some;\n", ssa_name(call), source))
            }
            "is_none" if *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = !{}.is_some;\n", ssa_name(call), source))
            }
            "unwrap" if *payload == Type::Bool && return_type == payload => {
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    if (!{}.is_some) lg_panic(\"unwrap sobre None\");\n    {} = {}.value;\n",
                    source, destination, source
                ));
            }
            "unwrap" if return_type == payload => {
                let option_type = option_type_name(payload).ok_or_else(|| {
                    err(
                        &self.source.name,
                        format!("Option<{payload:?}> sin representación C"),
                    )
                })?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = {}_unwrap(&{});\n",
                    destination, option_type, source
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "método Option<{payload:?}>.{name} no soportado o con retorno {:?}",
                        return_type
                    ),
                ));
            }
        }
        Ok(())
    }
}
