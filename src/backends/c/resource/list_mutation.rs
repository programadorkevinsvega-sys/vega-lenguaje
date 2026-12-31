use super::err;
use super::is_supported_list;
use super::list_element_type;
use super::list_storage_type;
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
    pub(super) fn emit_list_mutation(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListOperation,
        arguments: &[ValueId],
        inserted_id: Option<crate::resource_ir::DynamicElementId>,
    ) -> Result<()> {
        let expression = self.expression(call)?.clone();
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "ListMutate ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let list_ty = self.expression(container)?.ty.clone();
        let element_ty = list_element_type(&list_ty).cloned().ok_or_else(|| {
            err(
                &self.source.name,
                format!("ListMutate sobre tipo no List: {:?}", list_ty),
            )
        })?;
        if !is_supported_list(&list_ty) || *receiver != container || call_arguments != arguments {
            return Err(err(
                &self.source.name,
                format!(
                    "ListMutate ValueId {} no coincide con su receptor, tipo o argumentos",
                    call.0
                ),
            ));
        }
        let storage = list_storage_type(&list_ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin almacenamiento C: {:?}", list_ty),
            )
        })?;
        let target = self.list_mut_expression(container)?;
        match operation {
            crate::resource_ir::ListOperation::Push
                if matches!(name.as_str(), "push" | "append")
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == element_ty
                    && inserted_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::ListValue
                    }) =>
            {
                let argument = arguments[0];
                if element_ty == Type::I64 {
                    self.emit_expression(argument)?;
                    self.output.push_str(&format!(
                        "    {}_push({}, ssa_{});\n",
                        storage, target, argument.0
                    ));
                } else {
                    let value = self.owned_expression(argument)?;
                    self.output
                        .push_str(&format!("    {}_push({}, {});\n", storage, target, value));
                }
            }
            crate::resource_ir::ListOperation::Pop
                if name == "pop"
                    && arguments.is_empty()
                    && option_payload_type(&expression.ty) == Some(&element_ty)
                    && inserted_id.is_none()
                    && element_ty == Type::I64 =>
            {
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_pop({});\n",
                    ssa_name(call),
                    target
                ));
            }
            crate::resource_ir::ListOperation::Pop
                if name == "pop"
                    && arguments.is_empty()
                    && element_ty == Type::String
                    && option_payload_type(&expression.ty) == Some(&Type::String)
                    && inserted_id.is_none() =>
            {
                let option = option_type_name(&Type::String).expect("Option[String] has a C type");
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = ({}){{ .owner = {{ {}u, {}u, {}u }}, .active = 1 }};\n",
                    destination,
                    option,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
                self.output.push_str(&format!(
                    "    {}.is_some = lg_list_owned_str_pop({}, &{}.value);\n",
                    destination, target, destination
                ));
            }
            crate::resource_ir::ListOperation::Clear
                if name == "clear" && arguments.is_empty() && inserted_id.is_none() =>
            {
                self.output
                    .push_str(&format!("    {}_clear({});\n", storage, target));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación List {:?} no soportada o incoherente para '{}' con elemento {:?}",
                        operation, name, element_ty
                    ),
                ));
            }
        }
        self.executed_list_mutations.insert(call);
        self.emitted.insert(call);
        Ok(())
    }
}
