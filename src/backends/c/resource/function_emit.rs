use super::c_owned_type;
use super::err;
use super::ident;
use super::is_nominal_owned_type;
use super::is_option_i64;
use super::is_supported_option;
use super::local_name;
use super::result_types;
use super::ssa_name;
use super::BTreeSet;
use super::FrontendBinaryOp;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::Type;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit(mut self) -> Result<String> {
        let mut parameter_locals = BTreeSet::new();
        for parameter in &self.resource.params {
            parameter_locals.insert(parameter.local);
        }
        let return_type =
            c_owned_type(&self.resource.owner_model.return_type, None).ok_or_else(|| {
                err(
                    &self.source.name,
                    "tipo de retorno fuera del subconjunto Resource SSA C",
                )
            })?;
        let c_return = if self.source.name == "main" {
            "int".to_string()
        } else {
            return_type
        };
        let mut parameters = Vec::new();
        for parameter in &self.resource.params {
            let (ty, _mode) = self.local_type(parameter.local)?;
            let cty = c_owned_type(ty, Some(parameter.mode)).ok_or_else(|| {
                err(
                    &self.source.name,
                    "tipo de parámetro fuera del subconjunto Resource SSA C",
                )
            })?;
            if parameter.mode == ParamMode::Mut
                && (matches!(ty, Type::Bool | Type::I64) || is_nominal_owned_type(ty))
            {
                parameters.push(format!("{} *{}", cty, local_name(parameter.local)));
            } else if parameter.mode == ParamMode::Mut {
                return Err(err(
                    &self.source.name,
                    "parámetro mut String/scalar no soportado por Resource SSA C",
                ));
            } else {
                parameters.push(format!("{} {}", cty, local_name(parameter.local)));
            }
        }
        if self.source.name == "main" && !parameters.is_empty() {
            return Err(err(&self.source.name, "main no puede recibir parámetros"));
        }
        let symbol = if self.source.name == "main" {
            "main".into()
        } else {
            format!("vega_{}", ident(&self.source.name))
        };
        self.output.push_str(&format!(
            "{} {}({}) {{\n",
            c_return,
            symbol,
            if parameters.is_empty() {
                "void".into()
            } else {
                parameters.join(", ")
            }
        ));
        for (local, ty, mode) in &self.resource.locals {
            if parameter_locals.contains(local) || self.for_struct_bindings.contains_key(local) {
                continue;
            }
            let cty = c_owned_type(ty, *mode).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("local {} no soportado: {:?}", local.0, ty),
                )
            })?;
            let initializer = match ty {
                Type::String => "{0}",
                Type::Bool => "false",
                Type::I64 => "0",
                Type::Unit => "0",
                _ => "{0}",
            };
            self.output.push_str(&format!(
                "    {} {} = {};\n",
                cty,
                local_name(*local),
                initializer
            ));
        }
        let mut declared_locals = parameter_locals;
        declared_locals.extend(self.resource.locals.iter().map(|(local, _, _)| *local));
        for (value, local) in &self.resource.owner_model.temporary_values {
            if declared_locals.contains(local) {
                continue;
            }
            let ty = &self.expression(*value)?.ty;
            let cty = c_owned_type(ty, None).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("temporal de ValueId {} sin tipo C: {:?}", value.0, ty),
                )
            })?;
            self.output
                .push_str(&format!("    {} {} = {{0}};\n", cty, local_name(*local)));
            declared_locals.insert(*local);
        }
        for (local, block) in &self.for_struct_bindings {
            let ty = self.local_type(*local)?.0;
            let cty = c_owned_type(ty, None)
                .ok_or_else(|| err(&self.source.name, "elemento struct de ForNext sin tipo C"))?;
            self.output
                .push_str(&format!("    const {} *for_item_{} = NULL;\n", cty, block));
        }
        for expression in &self.resource.values {
            match &expression.ty {
                Type::String => {
                    let needs_owned_temp = match &expression.kind {
                        crate::resource_ir::ResourceValueOperation::Local(_) => {
                            self.owned_values.contains(&expression.id)
                        }
                        _ => !self.value_slots.contains_key(&expression.id),
                    };
                    if needs_owned_temp {
                        self.output.push_str(&format!(
                            "    lg_owned_str {} = {{0}};\n",
                            ssa_name(expression.id)
                        ));
                    }
                }
                Type::Bool => self
                    .output
                    .push_str(&format!("    bool {} = false;\n", ssa_name(expression.id))),
                Type::I64 => self
                    .output
                    .push_str(&format!("    int64_t {} = 0;\n", ssa_name(expression.id))),
                other if is_option_i64(other) => self.output.push_str(&format!(
                    "    lg_option_i64 {} = {{0}};\n",
                    ssa_name(expression.id)
                )),
                other if is_supported_option(other) => {
                    let cty = c_owned_type(other, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("Option SSA sin C type: {:?}", other),
                        )
                    })?;
                    self.output.push_str(&format!(
                        "    {} {} = {{0}};\n",
                        cty,
                        ssa_name(expression.id)
                    ));
                }
                Type::Unit => self.output.push_str(&format!(
                    "    lg_unit {} = (lg_unit)0; (void){};\n",
                    ssa_name(expression.id),
                    ssa_name(expression.id)
                )),
                other if other.is_resource() => {
                    let cty = c_owned_type(other, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo SSA propietario sin C type: {:?}", other),
                        )
                    })?;
                    self.output.push_str(&format!(
                        "    {} {} = {{0}};\n",
                        cty,
                        ssa_name(expression.id)
                    ));
                }
                other => {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "ValueId {} con tipo fuera del subconjunto Resource SSA C: {:?}",
                            expression.id.0, other
                        ),
                    ))
                }
            }
            if expression.ty == Type::String
                && matches!(
                    &expression.kind,
                    crate::resource_ir::ResourceValueOperation::Binary {
                        op: FrontendBinaryOp::Add,
                        ..
                    }
                )
            {
                self.output
                    .push_str(&format!("    lg_str joined_{} = {{0}};\n", expression.id.0));
            }
        }
        for block in &self.resource.blocks {
            if let crate::ownership_cfg::OwnershipTerminator::Try { operand, .. } =
                &block.terminator
            {
                let ty = &self.expression(*operand)?.ty;
                if result_types(ty).is_some() {
                    let cty = c_owned_type(ty, None)
                        .ok_or_else(|| err(&self.source.name, "Try sin tipo C"))?;
                    self.output
                        .push_str(&format!("    {} try_result_{} = {{0}};\n", cty, block.id));
                }
            }
            if matches!(
                &block.terminator,
                crate::ownership_cfg::OwnershipTerminator::ForNext { .. }
            ) {
                self.output.push_str(&format!(
                    "    bool for_started_{} = false;\n    int64_t for_index_{} = 0;\n",
                    block.id, block.id
                ));
            }
        }
        self.output
            .push_str(&format!("    goto vega_block_{};\n", self.resource.entry));
        for block in &self.resource.blocks {
            self.output
                .push_str(&format!("vega_block_{}: ;\n", block.id));
            self.deferred_return_drops.clear();
            for instruction in &block.instructions {
                self.emit_instruction(instruction, &block.terminator)?;
                if let ResourceInstruction {
                    kind: ResourceInstructionKind::AllocateString { value, .. },
                    ..
                } = instruction
                {
                    self.emit_deferred_expression_drops(*value)?;
                }
            }
            self.emit_terminator(block.id, &block.terminator)?;
        }
        for (local, _, _) in &self.resource.locals {
            if !self.for_struct_bindings.contains_key(local) {
                self.output
                    .push_str(&format!("    (void){};\n", local_name(*local)));
            }
        }
        for expression in &self.resource.values {
            let has_ssa_storage = match (&expression.ty, &expression.kind) {
                (Type::String, crate::resource_ir::ResourceValueOperation::Local(_)) => {
                    self.owned_values.contains(&expression.id)
                }
                (Type::String, _) => !self.value_slots.contains_key(&expression.id),
                _ => true,
            };
            if has_ssa_storage {
                self.output
                    .push_str(&format!("    (void){};\n", ssa_name(expression.id)));
            }
        }
        if self.pending_moves.values().any(|moves| !moves.is_empty())
            || self.completed_moves.values().any(|count| *count != 0)
            || self.remaining_move_events.values().any(|count| *count != 0)
        {
            return Err(err(&self.source.name, format!(
                "MoveOwner sin correspondencia de consumo en Resource SSA C: pending={:?}, completed={:?}, remaining={:?}",
                self.pending_moves, self.completed_moves, self.remaining_move_events
            )));
        }
        self.output.push_str("}\n\n");
        Ok(self.output)
    }
}
