use super::c_move_symbol;
use super::c_owned_drop;
use super::c_owned_type;
use super::err;
use super::is_option_i64;
use super::local_name;
use super::result_types;
use super::ssa_name;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_option_i64_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_option_i64(&self.expression(receiver)?.ty) || !arguments.is_empty() {
            return Err(err(
                &self.source.name,
                format!(
                    "Option[Int].{} requiere un receptor válido y cero argumentos",
                    name
                ),
            ));
        }
        self.emit_expression(receiver)?;
        match name {
            "is_some" if *return_type == Type::Bool => self.output.push_str(&format!(
                "    {} = ssa_{}.is_some;\n",
                ssa_name(call),
                receiver.0
            )),
            "is_none" if *return_type == Type::Bool => self.output.push_str(&format!(
                "    {} = !ssa_{}.is_some;\n",
                ssa_name(call), receiver.0
            )),
            "unwrap" if *return_type == Type::I64 => self.output.push_str(&format!(
                "    if (!ssa_{}.is_some) lg_panic(\"unwrap sobre None\");\n    {} = ssa_{}.value;\n",
                receiver.0,
                ssa_name(call),
                receiver.0
            )),
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "método Option[Int].{} no soportado o con retorno {:?}",
                        name, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn emit_result_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        let result = self.expression(receiver)?.clone();
        let (ok_type, _) = result_types(&result.ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("ValueId {} no es Result", receiver.0),
            )
        })?;
        if !arguments.is_empty() {
            return Err(err(
                &self.source.name,
                format!("Result.{name} no admite argumentos"),
            ));
        }
        match name {
            "is_ok" | "is_err" if *return_type == Type::Bool => {
                self.emit_expression(receiver)?;
                let source =
                    if let crate::resource_ir::ResourceValueOperation::Local(local) = result.kind {
                        if result.access == crate::resource_ir::ResourceAccess::Own {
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
                let predicate = if name == "is_ok" {
                    format!("{}.ok", source)
                } else {
                    format!("(!{}.ok)", source)
                };
                self.output
                    .push_str(&format!("    {} = {};\n", ssa_name(call), predicate));
            }
            "unwrap" if return_type == ok_type => {
                let result_c_type = c_owned_type(&result.ty, None)
                    .ok_or_else(|| err(&self.source.name, "Result sin tipo C"))?;
                let result_drop = c_owned_drop(&result.ty)
                    .ok_or_else(|| err(&self.source.name, "Result sin Drop C"))?;
                let payload_move = c_move_symbol(ok_type);
                let moved = self.owned_expression(receiver)?;
                let temporary = format!("result_unwrap_{}", call.0);
                self.output.push_str(&format!(
                    "    {} {} = {};\n    if (!{}.ok) lg_panic(\"unwrap sobre Err\");\n",
                    result_c_type, temporary, moved, temporary
                ));
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                if ok_type.is_resource() {
                    let move_symbol = payload_move.ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("payload Result sin move C: {:?}", ok_type),
                        )
                    })?;
                    self.output.push_str(&format!(
                        "    {} = {}(&{}.as.ok_v);\n",
                        destination, move_symbol, temporary
                    ));
                } else if *ok_type != Type::Unit {
                    self.output
                        .push_str(&format!("    {} = {}.as.ok_v;\n", destination, temporary));
                }
                self.output
                    .push_str(&format!("    {}(&{});\n", result_drop, temporary));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "método Result.{name} no soportado o con retorno {:?}",
                        return_type
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }
}
