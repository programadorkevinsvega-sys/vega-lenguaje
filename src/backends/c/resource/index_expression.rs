use super::err;
use super::is_list_i64;
use super::is_supported_map;
use super::map_mangle;
use super::map_types;
use super::ssa_name;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_index_expression(
        &mut self,
        id: ValueId,
        result_type: &Type,
        base: ValueId,
        index: ValueId,
    ) -> Result<()> {
        let base_type = self.expression(base)?.ty.clone();
        if let Some((key_type, value_type)) = map_types(&base_type) {
            if !is_supported_map(&base_type)
                || self.expression(index)?.ty != *key_type
                || *result_type != *value_type
                || !matches!(value_type, Type::I64 | Type::Bool | Type::String)
            {
                return Err(err(
                    &self.source.name,
                    "indexación Map requiere clave verificada y payload Copy Int/Bool",
                ));
            }
            if *value_type == Type::String {
                return if self.expression(id)?.access == crate::resource_ir::ResourceAccess::Read {
                    Ok(())
                } else {
                    Err(err(
                        &self.source.name,
                        "Map[String payload].index solo se materializa como vista read",
                    ))
                };
            }
            let map = self.map_view_expression(base)?;
            let key = if *key_type == Type::String {
                self.view_expression(index)?
            } else {
                self.emit_expression(index)?;
                ssa_name(index)
            };
            let map_name = map_mangle(&base_type)
                .ok_or_else(|| err(&self.source.name, "Map sin especialización C"))?;
            self.output.push_str(&format!(
                "    {} = *lg_{}_at({}, {});\n",
                ssa_name(id),
                map_name,
                map,
                key
            ));
        } else if !is_list_i64(&base_type)
            || self.expression(index)?.ty != Type::I64
            || *result_type != Type::I64
        {
            return Err(err(
                &self.source.name,
                "indexación C requiere List[Int] e índice Int",
            ));
        } else {
            self.emit_expression(index)?;
            let view = self.list_view_expression(base)?;
            self.output.push_str(&format!(
                "    {} = lg_list_i64_at({}, ssa_{});\n",
                ssa_name(id),
                view,
                index.0
            ));
        }
        Ok(())
    }
}
