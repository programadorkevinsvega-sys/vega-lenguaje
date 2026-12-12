//! Backend C directo para el subconjunto String de Resource SSA.
//! No recibe AST ni reconstruye decisiones de ownership.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::resource_ir::{ResourceInstruction, ResourceSsaFunction, ResourceSsaModule};
use crate::verified_ir::{
    FrontendAccess, FrontendCallable, FrontendExpression, FrontendExpressionKind,
    FrontendFunction, FrontendModule, FrontendBinaryOp, ParamMode, Type, ValueId,
};

#[derive(Debug, Clone)]
pub struct Error {
    pub function: String,
    pub message: String,
}

type Result<T> = std::result::Result<T, Error>;

fn err(function: &str, message: impl Into<String>) -> Error {
    Error { function: function.into(), message: message.into() }
}

fn ident(value: &str) -> String {
    let mut output = String::new();
    for (index, ch) in value.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if index == 0 && ch.is_ascii_digit() { output.push('_'); }
            output.push(ch);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() { "_vega".into() } else { output }
}

fn c_bytes(bytes: &[u8]) -> String {
    let mut output = String::from("\"");
    for byte in bytes {
        output.push_str(&format!("\\{:03o}", byte));
    }
    output.push('"');
    output
}

fn owner_kind(kind: crate::owner_model::OwnerIdentityKind) -> u32 {
    match kind {
        crate::owner_model::OwnerIdentityKind::Parameter => 0,
        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
        crate::owner_model::OwnerIdentityKind::Projection => 2,
        crate::owner_model::OwnerIdentityKind::Phi => 3,
        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
    }
}

fn c_type(ty: &Type, mode: Option<ParamMode>) -> Option<&'static str> {
    match ty {
        Type::String => Some(if mode == Some(ParamMode::Read) { "lg_str" } else { "lg_owned_str" }),
        Type::Bool => Some("bool"),
        Type::I64 => Some("int64_t"),
        Type::Unit => Some("lg_unit"),
        _ => None,
    }
}

fn local_name(local: crate::verified_ir::LocalId) -> String {
    format!("local_{}", local.0)
}

fn ssa_name(value: ValueId) -> String {
    format!("ssa_{}", value.0)
}


struct FunctionEmitter<'a> {
    source: &'a FrontendFunction,
    resource: &'a ResourceSsaFunction,
    functions: &'a HashMap<String, &'a FrontendFunction>,
    symbols: &'a HashMap<String, String>,
    expressions: BTreeMap<ValueId, &'a FrontendExpression>,
    emitted: BTreeSet<ValueId>,
    value_slots: HashMap<ValueId, crate::verified_ir::LocalId>,
    owned_values: BTreeSet<ValueId>,
    consumed_owned_values: BTreeSet<ValueId>,
    pending_moves: HashMap<crate::verified_ir::LocalId, Vec<String>>,
    completed_moves: HashMap<crate::verified_ir::LocalId, usize>,
    remaining_move_events: HashMap<crate::verified_ir::LocalId, usize>,
    next_transfer: usize,
    output: String,
}

impl<'a> FunctionEmitter<'a> {
    fn new(
        source: &'a FrontendFunction,
        resource: &'a ResourceSsaFunction,
        functions: &'a HashMap<String, &'a FrontendFunction>,
        symbols: &'a HashMap<String, String>,
    ) -> Self {
        let mut value_slots = resource.owner_model.temporary_values.iter().copied().collect::<HashMap<_, _>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::AllocateString { value, owner_slot: Some(slot), .. } = instruction {
                    value_slots.insert(*value, *slot);
                }
            }
        }
        let mut owned_values = source.expressions.iter()
            .filter(|expression| expression.ty == Type::String && expression.access == FrontendAccess::Own)
            .map(|expression| expression.id)
            .collect::<BTreeSet<_>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                match instruction {
                    ResourceInstruction::AssignOwner { value, .. } => {
                        if source.expressions.iter().any(|expression| expression.id == *value && expression.ty == Type::String) {
                            owned_values.insert(*value);
                        }
                    }
                    ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                        if let Some(FrontendExpression { kind: FrontendExpressionKind::Call { arguments, argument_modes, .. }, .. }) =
                            source.expressions.iter().find(|expression| expression.id == *call)
                        {
                            for (argument, mode) in arguments.iter().zip(argument_modes) {
                                if *mode == ParamMode::Own
                                    && source.expressions.iter().any(|expression| expression.id == *argument && expression.ty == Type::String)
                                {
                                    owned_values.insert(*argument);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let crate::ownership_cfg::OwnershipTerminator::Return(Some(value)) = &block.terminator {
                if resource.owner_model.return_type == Type::String {
                    owned_values.insert(*value);
                }
            }
        }
        let mut remaining_move_events = HashMap::new();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::MoveOwner { place } = instruction {
                    *remaining_move_events.entry(place.local).or_insert(0) += 1;
                }
            }
        }
        Self {
            source,
            resource,
            functions,
            symbols,
            expressions: source.expressions.iter().map(|expr| (expr.id, expr)).collect(),
            emitted: BTreeSet::new(),
            value_slots,
            owned_values,
            consumed_owned_values: BTreeSet::new(),
            pending_moves: HashMap::new(),
            completed_moves: HashMap::new(),
            remaining_move_events,
            next_transfer: 0,
            output: String::new(),
        }
    }

    fn expression(&self, id: ValueId) -> Result<&'a FrontendExpression> {
        self.expressions.get(&id).copied()
            .ok_or_else(|| err(&self.source.name, format!("ValueId {} inexistente", id.0)))
    }

    fn local_type(&self, local: crate::verified_ir::LocalId) -> Result<(&'a Type, Option<ParamMode>)> {
        self.resource.locals.get(local.0 as usize)
            .filter(|entry| entry.0 == local)
            .map(|entry| (&entry.1, entry.2))
            .ok_or_else(|| err(&self.source.name, format!("LocalId {} inexistente", local.0)))
    }

    fn owner_for(&self, value: ValueId) -> Result<crate::owner_model::OwnerId> {
        self.resource.owner_model.value_bindings.iter()
            .find(|binding| binding.value == value && binding.ty == Type::String)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| err(&self.source.name, format!("ValueId {} no conserva OwnerId String", value.0)))
    }

    fn emit_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction::AllocateString {
            value, owner_slot, owner, bytes, byte_len, capacity, ..
        } = instruction else { return Ok(false); };
        if usize::try_from(*byte_len).ok() != Some(bytes.len())
            || *capacity < *byte_len
            || std::str::from_utf8(bytes).is_err()
        {
            return Err(err(&self.source.name, format!("AllocateString inválido para OwnerId {:?}", owner)));
        }
        if !self.emitted.insert(*value) {
            return Err(err(&self.source.name, format!("ValueId {} asignado más de una vez", value.0)));
        }
        let kind = owner_kind(owner.kind);
        if let Some(slot) = owner_slot { self.value_slots.insert(*value, *slot); }
        let destination = self.value_slots.get(value).copied().map(local_name).unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_str_init(lg_lit({}, {}), {}u, {}u, {}u);\n",
            destination, c_bytes(bytes), byte_len, owner.function, owner.index, kind
        ));
         Ok(true)
    }

    fn view_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if expression.ty != Type::String {
            return Err(err(&self.source.name, format!("ValueId {} no es String", id.0)));
        }
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            let (_, mode) = self.local_type(*local)?;
            if mode == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*local)));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id) {
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*slot)));
        }
        Ok(format!("lg_owned_str_borrow(&{})", ssa_name(id)))
    }

    fn owned_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if expression.ty != Type::String {
            return Err(err(&self.source.name, format!("ValueId {} no es String propietario", id.0)));
        }
        if !self.consumed_owned_values.insert(id) {
            return Err(err(&self.source.name, format!("ValueId String {} se consume más de una vez", id.0)));
        }
        if let FrontendExpressionKind::Local(local) = expression.kind {
            if !self.emitted.insert(id) {
                self.output.push_str(&format!(
                    "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} ya consumido\");\n",
                    ssa_name(id), self.source.name, id.0
                ));
                return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
            }
            let source = if let Some(pending) = self.pending_moves.get_mut(&local).and_then(|moves| moves.pop()) {
                pending
            } else {
                if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(local).or_default() += 1;
                }
                local_name(local)
            };
            self.output.push_str(&format!(
                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                source, self.source.name, source
            ));
            self.output.push_str(&format!(
                "    {} = lg_owned_str_move(&{});\n",
                ssa_name(id), source
            ));
            return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id).copied() {
            let source = if let Some(pending) = self.pending_moves.get_mut(&slot).and_then(|moves| moves.pop()) {
                pending
            } else {
                if self.remaining_move_events.get(&slot).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(slot).or_default() += 1;
                }
                local_name(slot)
            };
            self.output.push_str(&format!(
                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner: slot {} inactivo\");\n",
                source, source
            ));
            return Ok(format!("lg_owned_str_move(&{})", source));
        }
        self.output.push_str(&format!(
            "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} inactivo\");\n",
            ssa_name(id), self.source.name, id.0
        ));
        Ok(format!("lg_owned_str_move(&{})", ssa_name(id)))
    }

    fn emit_expression(&mut self, id: ValueId) -> Result<()> {
        if self.emitted.contains(&id) { return Ok(()); }
        let expression = self.expression(id)?.clone();
        match expression.kind {
            FrontendExpressionKind::String(_) => {
                return Err(err(&self.source.name, format!(
                    "literal String ValueId {} no tiene AllocateString previo en Resource SSA", id.0
                )));
            }
            FrontendExpressionKind::Bool(value) => {
                self.output.push_str(&format!("    {} = {};\n", ssa_name(id), if value { "true" } else { "false" }));
            }
            FrontendExpressionKind::I64(value) => {
                self.output.push_str(&format!("    {} = INT64_C({});\n", ssa_name(id), value));
            }
            FrontendExpressionKind::Local(local) => {
                let (ty, mode) = self.local_type(local)?;
                match ty {
                    Type::String if expression.access == FrontendAccess::Own => {
                        if mode == Some(ParamMode::Read) {
                            return Err(err(&self.source.name, "no se puede mover un parámetro String read"));
                        }
                        let source = if let Some(pending) = self.pending_moves.get_mut(&local).and_then(|moves| moves.pop()) {
                            pending
                        } else {
                            if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                                *self.completed_moves.entry(local).or_default() += 1;
                            }
                            local_name(local)
                        };
                        self.output.push_str(&format!(
                            "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                            source, self.source.name, source
                        ));
                        self.output.push_str(&format!(
                            "    {} = lg_owned_str_move(&{});\n",
                            ssa_name(id), source
                        ));
                    }
                    Type::String => return Ok(()),
                    Type::Bool => self.output.push_str(&format!("    {} = {};\n", ssa_name(id), local_name(local))),
                    Type::I64 => self.output.push_str(&format!("    {} = {};\n", ssa_name(id), local_name(local))),
                    _ => return Err(err(&self.source.name, format!("lectura de local no soportada: {:?}", ty))),
                }
            }
            FrontendExpressionKind::Binary { op, left, right } => {
                let left_expr = self.expression(left)?.clone();
                let right_expr = self.expression(right)?.clone();
                if expression.ty == Type::String && op == FrontendBinaryOp::Add {
                    let left_view = self.view_expression(left)?;
                    let right_view = self.view_expression(right)?;
                    let owner = self.owner_for(id)?;
                    let joined = format!("joined_{}", id.0);
                    self.output.push_str(&format!(
                        "    if (!lg_try_str_concat({}, {}, &{})) lg_panic(\"fallo al concatenar String\");\n",
                        left_view, right_view, joined
                    ));
                    let destination = self.value_slots.get(&id).copied().map(local_name).unwrap_or_else(|| ssa_name(id));
                    self.output.push_str(&format!(
                        "    {} = lg_owned_str_init({}, {}u, {}u, {}u);\n",
                        destination, joined, owner.function, owner.index, owner_kind(owner.kind)
                    ));
                } else if left_expr.ty == Type::String && right_expr.ty == Type::String
                    && matches!(op, FrontendBinaryOp::Eq | FrontendBinaryOp::Ne)
                {
                    let left_view = self.view_expression(left)?;
                    let right_view = self.view_expression(right)?;
                    let comparator = format!("lg_str_eq({}, {})", left_view, right_view);
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        if op == FrontendBinaryOp::Eq { comparator } else { format!("!{}", comparator) }
                    ));
                } else if left_expr.ty == Type::I64 && right_expr.ty == Type::I64 {
                    self.emit_expression(left)?;
                    self.emit_expression(right)?;
                    match op {
                        FrontendBinaryOp::Add | FrontendBinaryOp::Sub | FrontendBinaryOp::Mul => {
                            let builtin = match op {
                                FrontendBinaryOp::Add => "__builtin_add_overflow",
                                FrontendBinaryOp::Sub => "__builtin_sub_overflow",
                                FrontendBinaryOp::Mul => "__builtin_mul_overflow",
                                _ => unreachable!(),
                            };
                            self.output.push_str(&format!(
                                "    if ({}(ssa_{}, ssa_{}, &{})) lg_panic(\"desbordamiento aritmetico Int\");\n",
                                builtin, left.0, right.0, ssa_name(id)
                            ));
                        }
                        FrontendBinaryOp::Div | FrontendBinaryOp::Rem => {
                            let operator = if op == FrontendBinaryOp::Div { "/" } else { "%" };
                            self.output.push_str(&format!(
                                "    if (ssa_{} == 0 || (ssa_{} == INT64_MIN && ssa_{} == -1)) lg_panic(\"division Int invalida\");\n    {} = ssa_{} {} ssa_{};\n",
                                right.0, left.0, right.0, ssa_name(id), left.0, operator, right.0
                            ));
                        }
                        FrontendBinaryOp::Eq | FrontendBinaryOp::Ne
                        | FrontendBinaryOp::Lt | FrontendBinaryOp::Le
                        | FrontendBinaryOp::Gt | FrontendBinaryOp::Ge => {
                            let operator = match op {
                                FrontendBinaryOp::Eq => "==", FrontendBinaryOp::Ne => "!=",
                                FrontendBinaryOp::Lt => "<", FrontendBinaryOp::Le => "<=",
                                FrontendBinaryOp::Gt => ">", FrontendBinaryOp::Ge => ">=",
                                _ => unreachable!(),
                            };
                            self.output.push_str(&format!(
                                "    {} = ssa_{} {} ssa_{};\n",
                                ssa_name(id), left.0, operator, right.0
                            ));
                        }
                        _ => return Err(err(&self.source.name, "operador Int no soportado en Resource SSA C")),
                    }
