use super::err;
use super::is_list_i64;
use super::is_list_string;
use super::is_supported_list;
use super::is_supported_map;
use super::list_element_type;
use super::local_name;
use super::map_key_type;
use super::map_mangle;
use super::map_value_type;
use super::option_payload_type;
use super::owned_list_type;
use super::owner_kind;
use super::ssa_name;
use super::supports_map_option_value;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_map_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapReadOperation,
        arguments: &[ValueId],
    ) -> Result<()> {
        let expression = self.expression(call)?;
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "MapRead ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        if *receiver != container || call_arguments != arguments || !is_supported_map(&map_type) {
            return Err(err(
                &self.source.name,
                format!(
                    "MapRead ValueId {} no coincide con su receptor o argumentos",
                    call.0
                ),
            ));
        }
        let map = self.map_view_expression(container)?;
        let map_name = map_mangle(&map_type).expect("supported Map has a generated name");
        match operation {
            crate::resource_ir::MapReadOperation::Get
                if name == "get"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && option_payload_type(&expression.ty) == map_value_type(&map_type)
                    && map_value_type(&map_type).is_some_and(supports_map_option_value) =>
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
                    "    {} = lg_{}_get({}, {});\n",
                    destination, map_name, map, key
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
            crate::resource_ir::MapReadOperation::ContainsKey
                if name == "contains_key"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && expression.ty == Type::Bool =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                self.output.push_str(&format!(
                    "    {} = lg_{}_contains_key({}, {});\n",
                    ssa_name(call),
                    map_name,
                    map,
                    key
                ));
            }
            crate::resource_ir::MapReadOperation::Keys
                if name == "keys"
                    && arguments.is_empty()
                    && ((key_type == Some(Type::String) && is_list_string(&expression.ty))
                        || (key_type == Some(Type::I64) && is_list_i64(&expression.ty))) =>
            {
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                if key_type == Some(Type::String) {
                    self.output.push_str(&format!(
                        "    {} = lg_owned_list_owned_str_init(lg_{}_keys({}), {}u, {}u, {}u);\n",
                        destination,
                        map_name,
                        map,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                } else {
                    self.output.push_str(&format!(
                        "    {} = lg_owned_list_i64_init(lg_{}_keys({}), {}u, {}u, {}u);\n",
                        destination,
                        map_name,
                        map,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                }
            }
            crate::resource_ir::MapReadOperation::Values
                if name == "values"
                    && arguments.is_empty()
                    && list_element_type(&expression.ty) == map_value_type(&map_type)
                    && is_supported_list(&expression.ty) =>
            {
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                let owned = owned_list_type(&expression.ty)
                    .expect("supported Map values have an owned List type");
                self.output.push_str(&format!(
                    "    {} = {}_init(lg_{}_values({}), {}u, {}u, {}u);\n",
                    destination,
                    owned,
                    map_name,
                    map,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
            }
            crate::resource_ir::MapReadOperation::Len
                if name == "len" && arguments.is_empty() && expression.ty == Type::I64 =>
            {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), map));
            }
            crate::resource_ir::MapReadOperation::IsEmpty
                if name == "is_empty" && arguments.is_empty() && expression.ty == Type::Bool =>
            {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), map));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación Map[Int, Int] {:?} no soportada o incoherente para `{}`",
                        operation, name
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }
}
