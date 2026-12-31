use super::err;
use super::is_supported_map;
use super::map_key_type;
use super::map_mangle;
use super::map_value_type;
use super::ssa_name;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_map_insert(
        &mut self,
        container: ValueId,
        key: ValueId,
        value: ValueId,
        key_id: crate::resource_ir::DynamicElementId,
        value_id: crate::resource_ir::DynamicElementId,
    ) -> Result<()> {
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        let value_type = map_value_type(&map_type).cloned();
        if !is_supported_map(&map_type)
            || key_type.as_ref() != Some(&self.expression(key)?.ty)
            || value_type.as_ref() != Some(&self.expression(value)?.ty)
            || key_id.container != container
            || value_id.container != container
            || key_id.role != crate::resource_ir::ElementRole::MapKey
            || value_id.role != crate::resource_ir::ElementRole::MapValue
            || key_id == value_id
        {
            return Err(err(
                &self.source.name,
                "MapInsert no conserva tipos o identidades independientes de clave y valor",
            ));
        }
        let key_value = if key_type == Some(Type::String) {
            self.owned_expression(key)?
        } else {
            self.emit_expression(key)?;
            ssa_name(key)
        };
        let value = if self.expression(value)?.ty.is_resource() {
            self.owned_expression(value)?
        } else {
            self.emit_expression(value)?;
            ssa_name(value)
        };
        let target = self.map_mut_expression(container)?;
        let name = map_mangle(&map_type).expect("supported Map has a generated name");
        self.output.push_str(&format!(
            "    lg_{}_set({}, {}, {});\n",
            name, target, key_value, value
        ));
        Ok(())
    }
}
