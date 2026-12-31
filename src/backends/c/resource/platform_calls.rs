use super::err;
use super::is_error_type;
use super::local_name;
use super::owner_kind;
use super::result_types;
use super::ssa_name;
use super::type_mangle;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_filesystem_call_expression(
        &mut self,
        id: ValueId,
        ty: &Type,
        name: &str,
        arguments: &[ValueId],
    ) -> Result<()> {
        let destination = self
            .value_slots
            .get(&id)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(id));
        match name {
            "fs.exists" | "fs::exists" => {
                if arguments.len() != 1 || *ty != Type::Bool {
                    return Err(err(
                        &self.source.name,
                        "fs.exists requiere una ruta y retorna Bool",
                    ));
                }
                let path = self.view_expression(arguments[0])?;
                self.output
                    .push_str(&format!("    {} = lg_fs_exists({});\n", destination, path));
            }
            "fs.read_to_string" | "fs::read_to_string" => {
                if arguments.len() != 1
                    || !matches!(
                        result_types(ty),
                        Some((Type::String, error)) if is_error_type(error)
                    )
                {
                    return Err(err(
                        &self.source.name,
                        "fs.read_to_string requiere Result[String, Error]",
                    ));
                }
                let path = self.view_expression(arguments[0])?;
                let owner = self.owner_for(id, ty)?;
                let result_name = type_mangle(ty)
                    .ok_or_else(|| err(&self.source.name, "Result fs sin tipo C"))?;
                let output_value = format!("fs_output_{}", id.0);
                let error_value = format!("fs_error_{}", id.0);
                self.output.push_str(&format!(
                                    "    lg_str {} = {{0}};\n    lg_Error {} = {{0}};\n    if (lg_fs_read_to_string({}, &{}, &{})) {{\n        {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = lg_owned_str_init({}, {}u, {}u, {}u) }} }};\n    }} else {{\n        {} = (lg_{}){{ .ok = false, .as = {{ .err_v = lg_move_Error(&{}) }} }};\n    }}\n",
                                    output_value,
                                    error_value,
                                    path,
                                    output_value,
                                    error_value,
                                    destination,
                                    result_name,
                                    output_value,
                                    owner.function,
                                    owner.index,
                                    owner_kind(owner.kind),
                                    destination,
                                    result_name,
                                    error_value
                                ));
            }
            "fs.write" | "fs::write" => {
                if arguments.len() != 2
                    || !matches!(
                        result_types(ty),
                        Some((Type::Unit, error)) if is_error_type(error)
                    )
                {
                    return Err(err(
                        &self.source.name,
                        "fs.write requiere ruta/contenido y retorna Result[Unit, Error]",
                    ));
                }
                let path = self.view_expression(arguments[0])?;
                let data = self.view_expression(arguments[1])?;
                let error_value = format!("fs_error_{}", id.0);
                let result_name = type_mangle(ty)
                    .ok_or_else(|| err(&self.source.name, "Result fs sin tipo C"))?;
                self.output.push_str(&format!(
                                    "    lg_Error {} = {{0}};\n    if (lg_fs_write({}, {}, &{})) {{\n        {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = 0 }} }};\n    }} else {{\n        {} = (lg_{}){{ .ok = false, .as = {{ .err_v = lg_move_Error(&{}) }} }};\n    }}\n",
                                    error_value,
                                    path,
                                    data,
                                    error_value,
                                    destination,
                                    result_name,
                                    destination,
                                    result_name,
                                    error_value
                                ));
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    pub(super) fn emit_network_listen_call_expression(
        &mut self,
        id: ValueId,
        ty: &Type,
        arguments: &[ValueId],
    ) -> Result<()> {
        let crate::resource_ir::ResourceValueOperation::Call {
            argument_modes,
            expected_argument_types,
            ..
        } = &self.expression(id)?.kind
        else {
            unreachable!()
        };
        if arguments.len() != 2
            || argument_modes.as_slice() != [ParamMode::Read, ParamMode::Read]
            || expected_argument_types.as_slice() != [Type::String, Type::I64]
            || !matches!(result_types(ty), Some((Type::Vega { head, .. }, error)) if head == "Listener" && is_error_type(error))
        {
            return Err(err(
                &self.source.name,
                "net.listen no coincide con contracts/externals.vgc",
            ));
        }
        let host = self.view_expression(arguments[0])?;
        self.emit_expression(arguments[1])?;
        let error_value = format!("net_error_{}", id.0);
        let listener = format!("net_listener_{}", id.0);
        let result_name = type_mangle(ty)
            .ok_or_else(|| err(&self.source.name, "net.listen Result sin tipo C"))?;
        let destination = self
            .value_slots
            .get(&id)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(id));
        self.output.push_str(&format!(
                            "    lg_Listener {} = {{ .fd = -1 }}; lg_Error {} = {{0}}; if (lg_net_listen({}, ssa_{}, &{}, &{})) {} = (lg_{}){{ .ok = true, .as = {{ .ok_v = {} }} }}; else {} = (lg_{}){{ .ok = false, .as = {{ .err_v = {} }} }};\n",
                            listener, error_value, host, arguments[1].0, listener, error_value,
                            destination, result_name, listener, destination, result_name, error_value
                        ));
        Ok(())
    }
}
