use super::c_owned_type;
use super::err;
use super::ident;
use super::is_supported_option;
use super::local_name;
use super::ssa_name;
use super::type_mangle;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;
use std::collections::BTreeSet;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_expression(&mut self, id: ValueId) -> Result<()> {
        if self.emitted.contains(&id) || self.executed_list_mutations.contains(&id) {
            self.emit_deferred_expression_drops(id)?;
            return Ok(());
        }
        let mut stack = vec![(id, false)];
        let mut active = BTreeSet::new();
        let mut completed = BTreeSet::new();
        while let Some((current, expanded)) = stack.pop() {
            if self.emitted.contains(&current) || self.executed_list_mutations.contains(&current) {
                continue;
            }
            if expanded {
                active.remove(&current);
                if completed.insert(current) {
                    self.emit_expression_once(current)?;
                }
                continue;
            }
            if completed.contains(&current) {
                continue;
            }
            if !active.insert(current) {
                return Err(err(
                    &self.source.name,
                    format!("ciclo al emitir Resource ValueId {}", current.0),
                ));
            }
            let operands = self.expression(current)?.kind.evaluation_operands();
            stack.push((current, true));
            for operand in operands.into_iter().rev() {
                if !self.emitted.contains(&operand) {
                    stack.push((operand, false));
                }
            }
        }
        Ok(())
    }

    fn emit_expression_once(&mut self, id: ValueId) -> Result<()> {
        if self.emitted.contains(&id) || self.executed_list_mutations.contains(&id) {
            self.emit_deferred_expression_drops(id)?;
            return Ok(());
        }
        let expression = self.expression(id)?.clone();
        match expression.kind {
            crate::resource_ir::ResourceValueOperation::String(_) => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "literal String ValueId {} no tiene AllocateString previo en Resource SSA",
                        id.0
                    ),
                ));
            }
            crate::resource_ir::ResourceValueOperation::List(_) => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "literal List ValueId {} no tiene Allocate previo en Resource SSA",
                        id.0
                    ),
                ));
            }
            crate::resource_ir::ResourceValueOperation::Bool(value) => {
                self.output.push_str(&format!(
                    "    {} = {};\n",
                    ssa_name(id),
                    if value { "true" } else { "false" }
                ));
            }
            crate::resource_ir::ResourceValueOperation::I64(value) => {
                self.output
                    .push_str(&format!("    {} = INT64_C({});\n", ssa_name(id), value));
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name)
                if name == "unit" && expression.ty == Type::Unit =>
            {
                self.output
                    .push_str(&format!("    {} = (lg_unit)0;\n", ssa_name(id)));
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name)
                if name == "None" && is_supported_option(&expression.ty) =>
            {
                self.output.push_str(&format!(
                    "    {} = ({} ){{0}};\n",
                    ssa_name(id),
                    c_owned_type(&expression.ty, None)
                        .ok_or_else(|| err(&self.source.name, "None sin tipo C"))?
                ));
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name) => {
                let enum_name = type_mangle(&expression.ty)
                    .ok_or_else(|| err(&self.source.name, "símbolo enum sin tipo concreto"))?;
                let layout = self
                    .layouts
                    .iter()
                    .find(|layout| layout.name == enum_name)
                    .ok_or_else(|| err(&self.source.name, "símbolo enum sin layout concreto"))?;
                let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } = &layout.kind
                else {
                    return Err(err(&self.source.name, "símbolo no pertenece a enum"));
                };
                if !variants
                    .iter()
                    .any(|variant| variant.name == *name && variant.fields.is_empty())
                {
                    return Err(err(
                        &self.source.name,
                        format!("variante sin payload {} no verificada", name),
                    ));
                }
                let destination = self
                    .value_slots
                    .get(&id)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(id));
                self.output.push_str(&format!(
                    "    {} = (lg_{}){{ .tag = lg_{}_T_{} }};\n",
                    destination,
                    enum_name,
                    enum_name,
                    ident(&name)
                ));
            }
            crate::resource_ir::ResourceValueOperation::Field { .. } => {
                self.emit_field_expression(id, &expression.ty, expression.access)?;
            }
            crate::resource_ir::ResourceValueOperation::Local(local) => {
                self.emit_local_expression(id, local, expression.access)?;
            }
            crate::resource_ir::ResourceValueOperation::Binary { op, left, right } => {
                self.emit_binary_expression(id, &expression.ty, op, left, right)?;
            }
            crate::resource_ir::ResourceValueOperation::Index { base, index } => {
                self.emit_index_expression(id, &expression.ty, base, index)?;
            }
            crate::resource_ir::ResourceValueOperation::Call {
                callee,
                arguments,
                receiver_mode,
                argument_modes,
                expected_argument_types,
            } => {
                self.emit_call_expression(
                    id,
                    &expression.ty,
                    crate::resource_ir::ResourceValueOperation::Call {
                        callee,
                        arguments,
                        receiver_mode,
                        argument_modes,
                        expected_argument_types,
                    },
                )?;
            }
            crate::resource_ir::ResourceValueOperation::Unary { op, operand } => {
                self.emit_expression(operand)?;
                if c_owned_type(&expression.ty, None).is_none() {
                    return Err(err(&self.source.name, "tipo Unary no soportado"));
                }
                match (op, expression.ty) {
                    (crate::verified_ir::UnaryOp::Negate, Type::I64) => {
                        self.output.push_str(&format!(
                            "    if (__builtin_sub_overflow(INT64_C(0), ssa_{}, &{})) lg_panic(\"desbordamiento aritmetico Int\");\n",
                            operand.0, ssa_name(id)
                        ))
                    }
                    (crate::verified_ir::UnaryOp::Not, Type::Bool) => self
                        .output
                        .push_str(&format!("    {} = !ssa_{};\n", ssa_name(id), operand.0)),
                    _ => return Err(err(&self.source.name, "combinación Unary no soportada")),
                }
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "expresión no soportada en Resource SSA C: {:?}",
                        expression.kind
                    ),
                ))
            }
        }
        self.emitted.insert(id);
        self.emit_deferred_expression_drops(id)?;
        Ok(())
    }
}
