use super::c_owned_type;
use super::err;
use super::ident;
use super::is_error_type;
use super::is_supported_option;
use super::layout_type_resource_type;
use super::local_name;
use super::option_payload_type;
use super::owner_kind;
use super::ssa_name;
use super::type_mangle;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_call_expression(
        &mut self,
        id: ValueId,
        ty: &Type,
        operation: crate::resource_ir::ResourceValueOperation,
    ) -> Result<()> {
        let crate::resource_ir::ResourceValueOperation::Call {
            callee,
            arguments,
            receiver_mode,
            argument_modes,
            expected_argument_types,
        } = operation
        else {
            unreachable!()
        };
        if let crate::resource_ir::ResourceCallable::Method { receiver, name } = callee {
            self.emit_method_call_expression(
                id,
                ty,
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                    arguments,
                    receiver_mode,
                    argument_modes,
                    expected_argument_types,
                },
            )?;
        } else {
            let crate::resource_ir::ResourceCallable::Named(name) = callee else {
                return Err(err(
                    &self.source.name,
                    "solo se admiten llamadas directas verificadas en Resource SSA C",
                ));
            };
            let enum_variant = match ty {
                Type::Vega { .. } => self.layouts.iter().find_map(|layout| {
                    (layout.name == type_mangle(ty)?)
                        .then(|| match &layout.kind {
                            crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } => {
                                variants
                                    .iter()
                                    .find(|variant| variant.name == name)
                                    .cloned()
                            }
                            _ => None,
                        })
                        .flatten()
                }),
                _ => None,
            };
            if let Some(variant) = enum_variant {
                if variant.fields.len() != arguments.len() {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "variante {} recibe {} campos, recibió {}",
                            name,
                            variant.fields.len(),
                            arguments.len()
                        ),
                    ));
                }
                let enum_name =
                    type_mangle(ty).ok_or_else(|| err(&self.source.name, "enum sin nombre C"))?;
                let mut fields = Vec::new();
                for (index, (field, argument)) in variant.fields.iter().zip(arguments).enumerate() {
                    let expected = layout_type_resource_type(&field.ty)
                        .ok_or_else(|| err(&self.source.name, "payload enum sin tipo concreto"))?;
                    if self.expression(argument)?.ty != expected {
                        return Err(err(&self.source.name, "payload de enum incompatible"));
                    }
                    let value = if expected.is_resource() {
                        self.owned_expression(argument)?
                    } else {
                        self.emit_expression(argument)?;
                        ssa_name(argument)
                    };
                    fields.push(format!(".f{} = {}", index, value));
                }
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output.push_str(&format!(
                    "    {} = (lg_{}){{ .tag = lg_{}_T_{}, .as.{} = {{ {} }} }};\n",
                    destination,
                    enum_name,
                    enum_name,
                    ident(&name),
                    ident(&name),
                    fields.join(", ")
                ));
            } else if name == "Some" && is_supported_option(ty) {
                let Some(payload) = option_payload_type(ty) else {
                    return Err(err(&self.source.name, "Some sin payload concreto"));
                };
                if arguments.len() != 1 || self.expression(arguments[0])?.ty != *payload {
                    return Err(err(
                        &self.source.name,
                        "Some requiere exactamente el payload tipado",
                    ));
                }
                let argument = arguments[0];
                let value = if payload.is_resource() {
                    self.owned_expression(argument)?
                } else {
                    self.emit_expression(argument)?;
                    ssa_name(argument)
                };
                let cty = c_owned_type(ty, None)
                    .ok_or_else(|| err(&self.source.name, "Option sin representación C"))?;
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output.push_str(&format!(
                    "    {} = ({}){{ .is_some = true, .value = {} }};\n",
                    destination, cty, value
                ));
            } else if name == "print" {
                if arguments.len() != 1 {
                    return Err(err(
                        &self.source.name,
                        "print requiere exactamente un argumento",
                    ));
                }
                let argument = arguments[0];
                let argument_type = &self.expression(argument)?.ty;
                let call = match argument_type {
                    Type::String => {
                        format!("lg_print_str({})", self.view_expression(argument)?)
                    }
                    Type::Bool => {
                        self.emit_expression(argument)?;
                        format!("lg_print_bool(ssa_{})", argument.0)
                    }
                    Type::I64 => {
                        self.emit_expression(argument)?;
                        format!("lg_print_int(ssa_{})", argument.0)
                    }
                    _ => {
                        return Err(err(
                            &self.source.name,
                            "tipo de print no soportado en Resource SSA C",
                        ))
                    }
                };
                self.output.push_str(&format!("    {};\n", call));
            } else if name == "to_string" {
                if arguments.len() != 1 || *ty != Type::String {
                    return Err(err(
                        &self.source.name,
                        "to_string requiere un argumento y retorna String",
                    ));
                }
                let argument = arguments[0];
                let argument_type = self.expression(argument)?.ty.clone();
                let converted = match argument_type {
                    Type::String => {
                        format!("lg_clone_str({})", self.view_expression(argument)?)
                    }
                    Type::Bool => {
                        self.emit_expression(argument)?;
                        format!("lg_clone_str(lg_bool_to_str(ssa_{}))", argument.0)
                    }
                    Type::I64 => {
                        self.emit_expression(argument)?;
                        format!("lg_int_to_str(ssa_{})", argument.0)
                    }
                    _ => {
                        return Err(err(
                            &self.source.name,
                            "to_string solo admite String, Bool e Int en Resource SSA C",
                        ))
                    }
                };
                let owner = self.owner_for(id, ty)?;
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output.push_str(&format!(
                    "    {} = lg_owned_str_init({}, {}u, {}u, {}u);\n",
                    destination,
                    converted,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
            } else if name == "error" {
                if arguments.len() != 1
                    || !is_error_type(ty)
                    || self.expression(arguments[0])?.ty != Type::String
                {
                    return Err(err(
                        &self.source.name,
                        "error requiere un String y retorna Error",
                    ));
                }
                let message = self.view_expression(arguments[0])?;
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output.push_str(&format!(
                    "    {} = lg_error(lg_clone_str({}));\n",
                    destination, message
                ));
            } else if matches!(
                name.as_str(),
                "fs.exists"
                    | "fs.read_to_string"
                    | "fs.write"
                    | "fs::exists"
                    | "fs::read_to_string"
                    | "fs::write"
            ) {
                self.emit_filesystem_call_expression(id, ty, &name, &arguments)?;
            } else if matches!(name.as_str(), "net.listen" | "net::listen") {
                self.emit_network_listen_call_expression(id, ty, &arguments)?;
            } else if self.external_calls.contains(&name) {
                self.emit_external_call_expression(id, ty, &name, &arguments)?;
            } else {
                self.emit_direct_function_call(id, ty, name, arguments)?;
            }
        }
        Ok(())
    }
}
