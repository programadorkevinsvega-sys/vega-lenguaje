use super::err;
use super::is_list_i64;
use super::is_list_string;
use super::is_option_i64;
use super::is_supported_list;
use super::local_name;
use super::option_payload_type;
use super::option_type_name;
use super::owner_kind;
use super::ssa_name;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_list_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_list_i64(&self.expression(receiver)?.ty) {
            return Err(err(
                &self.source.name,
                format!("método `{}` requiere List[Int]", name),
            ));
        }
        let view = self.list_view_expression(receiver)?;
        match name {
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            "contains"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && *return_type == Type::Bool =>
            {
                self.emit_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_contains({}, ssa_{});\n",
                    ssa_name(call),
                    view,
                    arguments[0].0
                ));
            }
            "get"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && is_option_i64(return_type) =>
            {
                self.emit_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_get({}, ssa_{});\n",
                    ssa_name(call),
                    view,
                    arguments[0].0
                ));
            }
            "clone" => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "List.clone ValueId {} no tiene ListClone previo en Resource SSA",
                        call.0
                    ),
                ));
            }
            "push" | "append" | "pop" | "clear" => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "List.{} ValueId {} no tiene ListMutate previo en Resource SSA",
                        name, call.0
                    ),
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "llamada List[Int].{} no soportada con firma {:?} -> {:?}",
                        name, arguments, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn emit_list_string_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_list_string(&self.expression(receiver)?.ty) {
            return Err(err(
                &self.source.name,
                format!("método `{}` requiere List[String]", name),
            ));
        }
        let view = self.list_string_view_expression(receiver)?;
        match name {
            "get"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && option_payload_type(return_type) == Some(&Type::String) =>
            {
                self.emit_expression(arguments[0])?;
                let option = option_type_name(&Type::String).expect("Option[String] type");
                let owner = self.owner_for(call, return_type)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = ({}){{ .owner = {{ {}u, {}u, {}u }}, .active = 1 }};\n    if (ssa_{} < 0 || ssa_{} >= {}.len) lg_panic(\"List[String].get fuera de rango\");\n    {}.is_some = true;\n    {}.value = lg_owned_str_clone_dynamic(&{}.ptr[ssa_{}]);\n",
                    destination, option, owner.function, owner.index, owner_kind(owner.kind), arguments[0].0, arguments[0].0, view, destination, destination, view, arguments[0].0
                ));
            }
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            "contains"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::String
                    && *return_type == Type::Bool =>
            {
                let key = self.view_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_owned_str_contains({}, {});\n",
                    ssa_name(call),
                    view,
                    key
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "llamada List[String].{} no soportada con firma {:?} -> {:?}",
                        name, arguments, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn emit_generic_list_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        let ty = &self.expression(receiver)?.ty;
        if !is_supported_list(ty) || is_list_i64(ty) || is_list_string(ty) {
            return Err(err(
                &self.source.name,
                format!(
                    "método `{}` requiere una List auxiliar, recibió {:?}",
                    name, ty
                ),
            ));
        }
        let view = self.generic_list_view_expression(receiver)?;
        match name {
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!("List auxiliar.{} no soportado para {:?}", name, ty),
                ));
            }
        }
        Ok(())
    }
}
