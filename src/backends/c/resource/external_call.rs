use super::c_owned_type;
use super::err;
use super::external_generic_symbol;
use super::external_symbol;
use super::local_name;
use super::ssa_name;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_external_call_expression(
        &mut self,
        id: ValueId,
        ty: &Type,
        name: &str,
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
        if arguments.len() != expected_argument_types.len()
            || arguments.len() != argument_modes.len()
        {
            return Err(err(
                &self.source.name,
                format!("firma externa incompleta para {}", name),
            ));
        }
        let mut args = Vec::new();
        for ((argument, expected), mode) in arguments
            .iter()
            .zip(expected_argument_types)
            .zip(argument_modes)
        {
            let actual = &self.expression(*argument)?.ty;
            if *actual == Type::String {
                args.push(match mode {
                    ParamMode::Own => self.owned_expression(*argument)?,
                    ParamMode::Read => {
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
                        return Err(err(
                            &self.source.name,
                            "parámetro externo String mut no soportado",
                        ))
                    }
                });
            } else if actual.is_resource() && *mode == ParamMode::Own {
                args.push(self.owned_expression(*argument)?);
            } else {
                if c_owned_type(expected, Some(*mode)).is_none() {
                    return Err(err(
                        &self.source.name,
                        format!("tipo de argumento externo no soportado: {:?}", expected),
                    ));
                }
                self.emit_expression(*argument)?;
                args.push(ssa_name(*argument));
            }
        }
        let specialized =
            external_generic_symbol(self.external_generics, name, expected_argument_types, ty);
        if self
            .external_generics
            .iter()
            .any(|declaration| declaration.name == name)
            && specialized.is_none()
        {
            return Err(err(
                &self.source.name,
                format!(
                    "no se pudo especializar extern C {} con tipos verificados",
                    name
                ),
            ));
        }
        let symbol = specialized.unwrap_or_else(|| external_symbol(name));
        let invocation = format!("{}({})", symbol, args.join(", "));
        if *ty == Type::Unit {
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
        Ok(())
    }
}
