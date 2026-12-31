use super::err;
use super::is_supported_map;
use super::local_name;
use super::map_key_type;
use super::map_mangle;
use super::map_value_type;
use super::option_payload_type;
use super::owner_kind;
use super::ssa_name;
use super::supports_map_option_value;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_map_mutation(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapOperation,
        arguments: &[ValueId],
        inserted_key_id: Option<crate::resource_ir::DynamicElementId>,
        inserted_value_id: Option<crate::resource_ir::DynamicElementId>,
    ) -> Result<()> {
        let expression = self.expression(call)?;
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            argument_modes,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "MapMutate ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        let value_type = map_value_type(&map_type).cloned();
        if *receiver != container || call_arguments != arguments || !is_supported_map(&map_type) {
            return Err(err(
                &self.source.name,
                format!(
                    "MapMutate ValueId {} no coincide con su receptor o argumentos",
                    call.0
                ),
            ));
        }
        let target = self.map_mut_expression(container)?;
        let map_name = map_mangle(&map_type).expect("supported Map has a generated name");
        match operation {
            crate::resource_ir::MapOperation::Insert
                if name == "insert"
                    && arguments.len() == 2
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && value_type.as_ref() == Some(&self.expression(arguments[1])?.ty)
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own, ParamMode::Own]
                    && inserted_key_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapKey
                    })
                    && inserted_value_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapValue
                    })
                    && inserted_key_id != inserted_value_id =>
            {
                let key = if key_type == Some(Type::String) {
                    self.owned_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                let value = if self.expression(arguments[1])?.ty.is_resource() {
                    self.owned_expression(arguments[1])?
                } else {
                    self.emit_expression(arguments[1])?;
                    ssa_name(arguments[1])
                };
                self.output.push_str(&format!(
                    "    lg_{}_set({}, {}, {});\n",
                    map_name, target, key, value
                ));
            }
            crate::resource_ir::MapOperation::Remove
                if name == "remove"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && option_payload_type(&expression.ty) == map_value_type(&map_type)
                    && map_value_type(&map_type).is_some_and(supports_map_option_value)
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = lg_{}_remove({}, {});\n",
                    destination, map_name, target, key
                ));
                if expression.ty.is_resource() {
                    let owner = self.owner_for(call, &expression.ty)?;
                    self.output.push_str(&format!(
                        "    {}.owner = (lg_owner_id){{ {}u, {}u, {}u }};\n",
                        destination,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                }
            }
            crate::resource_ir::MapOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                self.output
                    .push_str(&format!("    lg_{}_clear({});\n", map_name, target));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación Map admitido {:?} no soportada o incoherente para `{}`",
                        operation, name
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }
}
