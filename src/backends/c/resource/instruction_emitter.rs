use super::*;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        if self.emit_list_allocation(instruction)? {
            return Ok(());
        }
        if self.emit_map_allocation(instruction)? {
            return Ok(());
        }
        if self.emit_allocation(instruction)? {
            return Ok(());
        }
        match instruction {
            ResourceInstruction::ListClone { .. }
            | ResourceInstruction::MapClone { .. }
            | ResourceInstruction::ConstructResult { .. }
            | ResourceInstruction::ConstructStruct { .. } => {
                self.emit_owner_construction(instruction)
            }
            ResourceInstruction::ListInsert {
                container,
                element,
                id,
            } => {
                let list_type = self.expression(*container)?.ty.clone();
                let element_type = list_element_type(&list_type).cloned();
                if id.container != *container
                    || id.role != crate::resource_ir::ElementRole::ListValue
                    || !is_supported_list(&list_type)
                    || element_type.as_ref() != Some(&self.expression(*element)?.ty)
                {
                    return Err(err(
                        &self.source.name,
                        "ListInsert no conserva el tipo o la identidad del elemento",
                    ));
                }
                let element_value = if self.expression(*element)?.ty.is_resource() {
                    self.owned_expression(*element)?
                } else {
                    self.emit_expression(*element)?;
                    ssa_name(*element)
                };
                let target = self.list_mut_expression(*container)?;
                self.output.push_str(&format!(
                    "    lg_{}_push({}, {});\n",
                    owned_list_type(&list_type)
                        .ok_or_else(|| {
                            err(&self.source.name, "ListInsert sin instancia C propietaria")
                        })?
                        .trim_start_matches("lg_owned_"),
                    target,
                    element_value
                ));
                Ok(())
            }
            ResourceInstruction::MapInsert {
                container,
                key,
                value,
                key_id,
                value_id,
            } => self.emit_map_insert(*container, *key, *value, *key_id, *value_id),
            ResourceInstruction::MapRead {
                call,
                container,
                operation,
                arguments,
            } => self.emit_map_read(*call, *container, *operation, arguments),
            ResourceInstruction::ListRead {
                call,
                container,
                operation,
                arguments,
                signature,
                ..
            } => {
                let crate::resource_ir::ListReadOperation::Get = operation;
                self.emit_list_method(*call, *container, "get", arguments, &signature.result_type)?;
                self.emitted.insert(*call);
                Ok(())
            }
            ResourceInstruction::MapMutate {
                call,
                container,
                operation,
                arguments,
                inserted_key_id,
                inserted_value_id,
            } => self.emit_map_mutation(
                *call,
                *container,
                *operation,
                arguments,
                *inserted_key_id,
                *inserted_value_id,
            ),
            ResourceInstruction::BindPattern { .. }
            | ResourceInstruction::AssignPlace { .. }
            | ResourceInstruction::ListMutate { .. } => self.emit_pattern_assignment(instruction),
            ResourceInstruction::ReadOwner { .. }
            | ResourceInstruction::InitializeOwner { .. }
            | ResourceInstruction::BorrowOwner { .. }
            | ResourceInstruction::EndResourceBorrow { .. }
            | ResourceInstruction::AssumeVariant { .. } => self.emit_owner_reads(instruction),
            ResourceInstruction::MoveOwner { .. } => self.emit_owner_move(instruction),
            ResourceInstruction::DropOwner { .. }
            | ResourceInstruction::AssignLocal { .. }
            | ResourceInstruction::AssignOwner { .. } => {
                self.emit_owner_drop_assign(instruction, terminator)
            }
            ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                self.emit_expression(*call)
            }
            _ => Err(err(
                &self.source.name,
                format!("instrucción Resource SSA sin lowering C: {:?}", instruction),
            )),
        }
    }
}
