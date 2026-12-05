//! Target-independent, verified Vega IR v0.
//!
//! This module is deliberately independent from the AST and from every code
//! generator. Frontends lower only after type/contract/ownership analysis;
//! backends accept a Module only after verify() succeeds.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BorrowKind {
    Shared,
    Mutable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParamMode {
    Read,
    Mut,
    Own,
}

/// Types carried by the target-independent IR. Resource is an opaque,
/// non-Copy owner at this layer; its concrete layout belongs to a later
/// verified type-layout description and to the selected backend.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Type {
    Unit,
    Bool,
    I64,
    F64,
    String,
    Resource(String),
    Ref {
        kind: BorrowKind,
        pointee: Box<Type>,
    },
}

impl Type {
    pub fn is_copy(&self) -> bool {
        matches!(self, Self::Unit | Self::Bool | Self::I64 | Self::F64)
            || matches!(self, Self::Ref { kind: BorrowKind::Shared, .. })
    }

    pub fn is_reference(&self) -> bool {
        matches!(self, Self::Ref { .. })
    }

    pub fn is_resource(&self) -> bool {
        !self.is_copy() && !self.is_reference() && *self != Self::Unit
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalDecl {
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub local: LocalId,
    pub mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueDef {
    pub id: ValueId,
    /// Result types are explicit in the serialized IR and are checked against
    /// the instruction semantics by the verifier.
    pub ty: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constant {
    Bool(bool),
    I64(i64),
    F64Bits(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverflowMode {
    Checked,
    Wrapping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinarySemantics {
    Integer { overflow: OverflowMode },
    IntegerComparison,
    FloatIeee,
    Boolean,
    Equality,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub result: Option<ValueDef>,
    pub kind: InstructionKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstructionKind {
    Const {
        value: Constant,
    },
    LoadCopy {
        local: LocalId,
    },
    Store {
        local: LocalId,
        value: ValueId,
    },
    MoveOut {
        local: LocalId,
    },
    Borrow {
        local: LocalId,
        kind: BorrowKind,
    },
    EndBorrow {
        borrow: ValueId,
    },
    Unary {
        op: UnaryOp,
        operand: ValueId,
        integer_overflow: Option<OverflowMode>,
    },
    Binary {
        op: BinaryOp,
        left: ValueId,
        right: ValueId,
        semantics: BinarySemantics,
    },
    Call {
        callee: String,
        args: Vec<ValueId>,
    },
    Drop {
        local: LocalId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminator {
    Jump(BlockId),
    Branch {
        condition: ValueId,
        then_block: BlockId,
        else_block: BlockId,
    },
    Return(Option<ValueId>),
    /// An explicit non-returning edge (for example, a proven abort/trap).
    /// All owned locals and active loans must still be cleaned before this
    /// terminator; panic/unwind semantics are not implicit in the IR.
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub params: Vec<Parameter>,
    pub return_type: Type,
    /// Locals are indexed by LocalId; parameters are aliases into this table.
    pub locals: Vec<LocalDecl>,
    pub entry: BlockId,
    /// Blocks are stored in dense BlockId order: blocks[n].id == BlockId(n).
    pub blocks: Vec<BasicBlock>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Module {
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub function: String,
    pub block: Option<BlockId>,
    pub instruction: Option<usize>,
    pub message: String,
}

impl Diagnostic {
    fn function(function: &Function, message: impl Into<String>) -> Self {
        Self {
            function: function.name.clone(),
            block: None,
            instruction: None,
            message: message.into(),
        }
    }

    fn at(
        function: &Function,
        block: BlockId,
        instruction: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            function: function.name.clone(),
            block: Some(block),
            instruction,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug)]
struct Signature {
    params: Vec<(Type, ParamMode)>,
    return_type: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Definition {
    ty_index: usize,
    block: BlockId,
    instruction: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Loan {
    local: LocalId,
    kind: BorrowKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalState {
    Uninitialized,
    Initialized,
    Moved,
    Dropped,
    Unavailable,
    MaybeInitialized,
    BorrowedRead,
    BorrowedMut,
}

impl LocalState {
    fn is_initialized(self) -> bool {
        matches!(
            self,
            Self::Initialized | Self::BorrowedRead | Self::BorrowedMut
        )
    }

    fn is_definitely_uninitialized(self) -> bool {
        matches!(
            self,
            Self::Uninitialized | Self::Moved | Self::Dropped | Self::Unavailable
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FlowState {
    locals: Vec<LocalState>,
    loans: BTreeMap<ValueId, Loan>,
    incompatible_loan_merge: bool,
}

impl FlowState {
    fn join(&self, other: &Self) -> Self {
        let locals = self
            .locals
            .iter()
            .zip(&other.locals)
            .map(|(left, right)| {
                if left == right {
                    *left
                } else if left.is_definitely_uninitialized()
                    && right.is_definitely_uninitialized()
                {
                    LocalState::Unavailable
                } else {
                    LocalState::MaybeInitialized
                }
            })
            .collect();

        let mut loans = self.loans.clone();
        for (id, loan) in &other.loans {
            loans.insert(*id, *loan);
        }

        Self {
            locals,
            loans,
            incompatible_loan_merge: self.incompatible_loan_merge
                || other.incompatible_loan_merge
                || self.loans != other.loans,
        }
    }
}

#[derive(Clone, Debug)]
struct FunctionContext<'a> {
    function: &'a Function,
    signatures: &'a BTreeMap<String, Signature>,
    definitions: BTreeMap<ValueId, Definition>,
    value_types: Vec<Type>,
    parameter_modes: BTreeMap<LocalId, ParamMode>,
    successors: Vec<Vec<BlockId>>,
    dominators: Vec<BTreeSet<BlockId>>,
    borrow_sources: BTreeMap<ValueId, Loan>,
}

pub fn verify(module: &Module) -> Result<(), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut signatures = BTreeMap::new();

    for function in &module.functions {
        if function.name.trim().is_empty() {
            diagnostics.push(Diagnostic::function(
                function,
                "el nombre de función no puede estar vacío",
            ));
            continue;
        }
        let signature = signature_of(function);
        if signatures.insert(function.name.clone(), signature).is_some() {
            diagnostics.push(Diagnostic::function(
                function,
                format!("función duplicada '{}'", function.name),
            ));
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    for function in &module.functions {
        verify_function(function, &signatures, &mut diagnostics);
    }

    if diagnostics.is_empty() {
        Ok(())
    } else {
        diagnostics.sort_by(|left, right| {
            (
                &left.function,
                left.block,
                left.instruction,
                &left.message,
            )
                .cmp(&(
                    &right.function,
                    right.block,
                    right.instruction,
                    &right.message,
                ))
        });
        diagnostics.dedup();
        Err(diagnostics)
    }
}

fn signature_of(function: &Function) -> Signature {
    let params = function
        .params
        .iter()
        .map(|param| {
            let ty = function
                .locals
                .get(param.local.0 as usize)
                .map(|local| local.ty.clone())
                .unwrap_or(Type::Unit);
            (ty, param.mode)
        })
        .collect();

    Signature {
        params,
        return_type: function.return_type.clone(),
    }
}

fn verify_function(
    function: &Function,
    signatures: &BTreeMap<String, Signature>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if function.blocks.is_empty() {
        diagnostics.push(Diagnostic::function(function, "la función no tiene bloques"));
        return;
    }
    if function.entry.0 as usize >= function.blocks.len() {
        diagnostics.push(Diagnostic::function(function, "el bloque de entrada no existe"));
        return;
    }

    let mut parameter_modes = BTreeMap::new();
    for parameter in &function.params {
        let Some(local) = function.locals.get(parameter.local.0 as usize) else {
            diagnostics.push(Diagnostic::function(
                function,
                format!("parámetro referencia un local inexistente: {}", parameter.local.0),
            ));
            continue;
        };
        if parameter_modes
            .insert(parameter.local, parameter.mode)
            .is_some()
        {
            diagnostics.push(Diagnostic::function(
                function,
                format!("local {} aparece más de una vez como parámetro", parameter.local.0),
            ));
        }
        if local.ty == Type::Unit || local.ty.is_reference() {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el parámetro '{}' tiene un tipo no válido", local.name),
            ));
        }
        if parameter.mode == ParamMode::Mut && !local.mutable {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el parámetro mut '{}' requiere un local mutable", local.name),
            ));
        }
    }

    if !valid_type(&function.return_type) {
        diagnostics.push(Diagnostic::function(
            function,
            format!("tipo de retorno no válido: {:?}", function.return_type),
        ));
    }

    for local in &function.locals {
        if !valid_type(&local.ty) {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el local '{}' declara un tipo no válido: {:?}", local.name, local.ty),
            ));
        }
        if local.ty == Type::Unit || local.ty.is_reference() {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el local '{}' no puede almacenar Unit ni referencias; las referencias son valores temporales de préstamo",
                    local.name
                ),
            ));
        }
        if matches!(&local.ty, Type::Resource(name) if name.trim().is_empty()) {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el local '{}' declara un recurso sin nombre de tipo", local.name),
            ));
        }
    }

    if function.return_type.is_reference() {
        diagnostics.push(Diagnostic::function(
            function,
            "un retorno prestado requiere metadatos de procedencia 'from'; esta versión de IR aún no los representa",
        ));
    }

    let (predecessors, successors, cfg_valid) = build_cfg(function, diagnostics);
    if !cfg_valid {
        return;
    }
    let reachable = reachable_blocks(function.entry, &successors);
    for block in &function.blocks {
        if !reachable.contains(&block.id) {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el bloque {} es inalcanzable", block.id.0),
            ));
        }
    }
    if predecessors
        .get(function.entry.0 as usize)
        .is_some_and(|preds| !preds.is_empty())
    {
        diagnostics.push(Diagnostic::function(
            function,
            "el bloque de entrada no puede tener predecesores",
        ));
    }

    let dominators = compute_dominators(function.entry, &predecessors, &reachable);
    let mut definitions = BTreeMap::new();
    let mut value_types = Vec::new();
    let mut has_value_id = BTreeSet::new();

    for block in &function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            if let Some(result) = &instruction.result {
                if !has_value_id.insert(result.id) {
                    diagnostics.push(Diagnostic::at(
                        function,
                        block.id,
                        Some(index),
                        format!("ValueId {} está definido más de una vez", result.id.0),
                    ));
                    continue;
                }
                let slot = value_types.len();
                value_types.push(result.ty.clone());
                definitions.insert(
                    result.id,
                    Definition {
                        ty_index: slot,
                        block: block.id,
                        instruction: index,
                    },
                );
            }
        }
    }

    let mut borrow_sources = BTreeMap::new();
    for block in &function.blocks {
        for instruction in &block.instructions {
            if let (
                Some(result),
                InstructionKind::Borrow { local, kind },
            ) = (&instruction.result, &instruction.kind)
            {
                borrow_sources.insert(result.id, Loan { local: *local, kind: *kind });
            }
        }
    }

    let context = FunctionContext {
        function,
        signatures,
        definitions,
        value_types,
        parameter_modes,
        successors,
        dominators,
        borrow_sources,
    };

    verify_value_uses(&context, diagnostics);
    verify_instruction_types(&context, diagnostics);
    verify_owned_temporaries(&context, diagnostics);
    verify_flow(&context, &reachable, diagnostics);
}

fn build_cfg(
    function: &Function,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<Vec<BlockId>>, Vec<Vec<BlockId>>, bool) {
    let count = function.blocks.len();
    let mut valid = true;
    let mut predecessors = vec![Vec::new(); count];
    let mut successors = vec![Vec::new(); count];

    for (index, block) in function.blocks.iter().enumerate() {
        if block.id.0 as usize != index {
            valid = false;
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "los bloques deben estar en orden denso: posición {} contiene BlockId {}",
                    index, block.id.0
                ),
            ));
        }

        let targets: Vec<BlockId> = match block.terminator {
            Terminator::Jump(target) => vec![target],
            Terminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![then_block, else_block],
            Terminator::Return(_) | Terminator::Unreachable => Vec::new(),
        };

        for target in targets {
            let Some(target_preds) = predecessors.get_mut(target.0 as usize) else {
                valid = false;
                diagnostics.push(Diagnostic::at(
                    function,
                    block.id,
                    None,
                    format!("salto a bloque inexistente {}", target.0),
                ));
                continue;
            };
            target_preds.push(block.id);
            successors[index].push(target);
        }
    }

    for preds in &mut predecessors {
        preds.sort();
        preds.dedup();
    }
    for succs in &mut successors {
        succs.sort();
        succs.dedup();
    }

    (predecessors, successors, valid)
}

fn reachable_blocks(entry: BlockId, successors: &[Vec<BlockId>]) -> BTreeSet<BlockId> {
    let mut reachable = BTreeSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(entry);

    while let Some(block) = queue.pop_front() {
        if !reachable.insert(block) {
            continue;
        }
        if let Some(next) = successors.get(block.0 as usize) {
            queue.extend(next.iter().copied());
        }
    }
    reachable
}

fn compute_dominators(
    entry: BlockId,
    predecessors: &[Vec<BlockId>],
    reachable: &BTreeSet<BlockId>,
) -> Vec<BTreeSet<BlockId>> {
    let mut dominators = vec![BTreeSet::new(); predecessors.len()];
    for block in reachable {
        if *block == entry {
            dominators[block.0 as usize].insert(entry);
        } else {
            dominators[block.0 as usize] = reachable.clone();
        }
    }

    let mut changed = true;
    while changed {
        changed = false;
        for block in reachable.iter().copied().filter(|block| *block != entry) {
            let preds = &predecessors[block.0 as usize];
            let mut next = if let Some(first) = preds.first() {
                dominators[first.0 as usize].clone()
            } else {
                BTreeSet::new()
            };
            for predecessor in preds.iter().skip(1) {
                next = next
                    .intersection(&dominators[predecessor.0 as usize])
                    .copied()
                    .collect();
            }
            next.insert(block);
            if next != dominators[block.0 as usize] {
                dominators[block.0 as usize] = next;
                changed = true;
            }
        }
    }
    dominators
}

fn value_type<'a>(context: &'a FunctionContext<'_>, id: ValueId) -> Option<&'a Type> {
    let definition = context.definitions.get(&id)?;
    context.value_types.get(definition.ty_index)
}

fn verify_value_uses(
    context: &FunctionContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let function = context.function;
    for block in &function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            let uses = instruction_uses(&instruction.kind);
            for value in uses {
                verify_value_use(context, value, block.id, Some(index), diagnostics);
            }
        }

        let uses = match block.terminator {
            Terminator::Branch { condition, .. } => vec![condition],
            Terminator::Return(Some(value)) => vec![value],
            Terminator::Jump(_) | Terminator::Return(None) | Terminator::Unreachable => Vec::new(),
        };
        for value in uses {
            verify_value_use(
                context,
                value,
                block.id,
                Some(block.instructions.len()),
                diagnostics,
            );
        }
    }
}

fn instruction_uses(kind: &InstructionKind) -> Vec<ValueId> {
    match kind {
        InstructionKind::Const { .. }
        | InstructionKind::LoadCopy { .. }
        | InstructionKind::MoveOut { .. }
        | InstructionKind::Borrow { .. }
        | InstructionKind::Drop { .. } => Vec::new(),
        InstructionKind::Store { value, .. } => vec![*value],
        InstructionKind::EndBorrow { borrow } => vec![*borrow],
        InstructionKind::Unary { operand, .. } => vec![*operand],
        InstructionKind::Binary { left, right, .. } => vec![*left, *right],
        InstructionKind::Call { args, .. } => args.clone(),
    }
}

fn verify_value_use(
    context: &FunctionContext<'_>,
    value: ValueId,
    use_block: BlockId,
    use_instruction: Option<usize>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(definition) = context.definitions.get(&value) else {
        diagnostics.push(Diagnostic::at(
            context.function,
            use_block,
            use_instruction,
            format!("uso de ValueId {} sin definición", value.0),
        ));
        return;
    };

    let dominates = if definition.block == use_block {
        use_instruction.is_some_and(|index| definition.instruction < index)
    } else {
        context
            .dominators
            .get(use_block.0 as usize)
            .is_some_and(|set| set.contains(&definition.block))
    };

    if !dominates {
        diagnostics.push(Diagnostic::at(
            context.function,
            use_block,
            use_instruction,
            format!(
                "ValueId {} no está definido antes del uso ni domina este punto",
                value.0
            ),
        ));
    }
}

fn check_result(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    instruction: &Instruction,
    expected: Option<Type>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match (&instruction.result, expected) {
        (None, None) => {}
        (Some(result), Some(expected)) if result.ty == expected => {}
        (Some(result), Some(expected)) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "tipo declarado {:?} para ValueId {} no coincide con el tipo requerido {:?}",
                result.ty, result.id.0, expected
            ),
        )),
        (None, Some(expected)) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!("falta resultado de tipo {:?} en la instrucción", expected),
        )),
        (Some(result), None) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "la instrucción no produce resultado, pero declara ValueId {}",
                result.id.0
            ),
        )),
    }
}

fn verify_instruction_types(
    context: &FunctionContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for block in &context.function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            let expected = match &instruction.kind {
                InstructionKind::Const { value } => Some(match value {
                    Constant::Bool(_) => Type::Bool,
                    Constant::I64(_) => Type::I64,
                    Constant::F64Bits(_) => Type::F64,
                }),
                InstructionKind::LoadCopy { local } => match local_decl(context.function, *local) {
                    Some(decl) if decl.ty.is_copy() && !decl.ty.is_reference() => {
                        Some(decl.ty.clone())
                    }
                    Some(decl) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!(
                                "LoadCopy requiere tipo Copy; '{}' tiene {:?}",
                                decl.name, decl.ty
                            ),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("LoadCopy referencia local inexistente {}", local.0),
                        ));
                        None
                    }
                },
                InstructionKind::Store { local, value } => {
                    let local_type = local_decl(context.function, *local).map(|decl| decl.ty.clone());
                    let value_type = value_type(context, *value).cloned();
                    if local_type.is_none() || value_type.is_none() {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            "Store referencia un local o valor inexistente",
                        ));
                    } else if local_type != value_type {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!(
                                "Store recibe {:?}, pero el local requiere {:?}",
                                value_type, local_type
                            ),
                        ));
                    }
                    None
                }
                InstructionKind::MoveOut { local } => match local_decl(context.function, *local) {
                    Some(decl) if decl.ty.is_resource() => Some(decl.ty.clone()),
                    Some(decl) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("MoveOut requiere un recurso no-Copy; '{}' es {:?}", decl.name, decl.ty),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("MoveOut referencia local inexistente {}", local.0),
                        ));
                        None
                    }
                },
                InstructionKind::Borrow { local, kind } => {
                    match local_decl(context.function, *local) {
                        Some(decl) => Some(Type::Ref {
                            kind: *kind,
                            pointee: Box::new(decl.ty.clone()),
                        }),
                        None => {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                format!("Borrow referencia local inexistente {}", local.0),
                            ));
                            None
                        }
                    }
                }
                InstructionKind::EndBorrow { borrow } => {
                    match value_type(context, *borrow) {
                        Some(Type::Ref { .. }) => None,
                        Some(other) => {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                format!("EndBorrow requiere una referencia, recibió {:?}", other),
                            ));
                            None
                        }
                        None => {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                format!("EndBorrow referencia ValueId inexistente {}", borrow.0),
                            ));
                            None
                        }
                    }
                }
                InstructionKind::Unary {
                    op,
                    operand,
                    integer_overflow,
                } => {
                    let operand_type = value_type(context, *operand);
                    match (op, operand_type) {
                        (UnaryOp::Not, Some(Type::Bool)) if integer_overflow.is_none() => {
                            Some(Type::Bool)
                        }
                        (UnaryOp::Negate, Some(Type::I64))
                            if integer_overflow.is_some() =>
                        {
                            Some(Type::I64)
                        }
                        (UnaryOp::Negate, Some(Type::F64))
                            if integer_overflow.is_none() =>
                        {
                            Some(Type::F64)
                        }
                        _ => {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                "operación unaria incompatible con el tipo o la política de overflow",
                            ));
                            None
                        }
                    }
                }
                InstructionKind::Binary {
                    op,
                    left,
                    right,
                    semantics,
                } => {
                    let left_type = value_type(context, *left);
                    let right_type = value_type(context, *right);
                    verify_binary_type(
                        context,
                        block.id,
                        index,
                        BinaryCheck {
                            op: *op,
                            left: left_type,
                            right: right_type,
                            semantics: *semantics,
                        },
                        diagnostics,
                    )
                }
                InstructionKind::Call { callee, args } => {
                    match context.signatures.get(callee) {
                        Some(signature) => {
                            if args.len() != signature.params.len() {
                                diagnostics.push(Diagnostic::at(
                                    context.function,
                                    block.id,
                                    Some(index),
                                    format!(
                                        "llamada a '{}' con {} argumentos; se esperaban {}",
                                        callee,
                                        args.len(),
                                        signature.params.len()
                                    ),
                                ));
                            }
                            verify_call_aliasing(context, block.id, index, args, diagnostics);
                            for (argument, (parameter_type, mode)) in
                                args.iter().zip(&signature.params)
                            {
                                let actual = value_type(context, *argument);
                                let valid = match (mode, parameter_type, actual) {
                                    (ParamMode::Read, ty, Some(actual)) if ty.is_copy() => {
                                        actual == ty
                                    }
                                    (ParamMode::Read, ty, Some(Type::Ref { kind: BorrowKind::Shared, pointee })) => {
                                        pointee.as_ref() == ty
                                    }
                                    (ParamMode::Mut, ty, Some(Type::Ref { kind: BorrowKind::Mutable, pointee })) => {
                                        pointee.as_ref() == ty
                                    }
                                    (ParamMode::Own, ty, Some(actual)) => {
                                        actual == ty && !actual.is_reference()
                                    }
                                    _ => false,
                                };
                                if !valid {
                                    diagnostics.push(Diagnostic::at(
                                        context.function,
                                        block.id,
                                        Some(index),
                                        format!(
                                            "argumento {:?} incompatible con parámetro {:?} {:?} de '{}'",
                                            actual, mode, parameter_type, callee
                                        ),
                                    ));
                                }
                            }
                            if signature.return_type == Type::Unit {
                                None
                            } else {
                                Some(signature.return_type.clone())
                            }
                        }
                        None => {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                format!("llamada a '{}' sin firma verificada", callee),
                            ));
                            None
                        }
                    }
                }
                InstructionKind::Drop { local } => match local_decl(context.function, *local) {
                    Some(decl) if decl.ty.is_resource() => None,
                    Some(decl) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("Drop requiere un recurso propietario; '{}' es {:?}", decl.name, decl.ty),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("Drop referencia local inexistente {}", local.0),
                        ));
                        None
                    }
                },
            };
            check_result(
                context,
                block.id,
                index,
                instruction,
                expected,
                diagnostics,
            );
        }

        match block.terminator {
            Terminator::Branch { condition, .. } => {
                if value_type(context, condition) != Some(&Type::Bool) {
                    diagnostics.push(Diagnostic::at(
                        context.function,
                        block.id,
                        None,
                        "la condición de Branch debe ser Bool",
                    ));
                }
            }
            Terminator::Return(value) => match (value, &context.function.return_type) {
                (None, Type::Unit) => {}
                (Some(value), expected) if value_type(context, value) == Some(expected) => {
                    if expected.is_reference() {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            "no se puede retornar una referencia sin procedencia 'from' verificada",
                        ));
                    }
                }
                (None, expected) => diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    format!("falta retorno de tipo {:?}", expected),
                )),
                (Some(value), expected) => diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    format!(
                        "retorno ValueId {} de tipo {:?}; la función retorna {:?}",
                        value.0,
                        value_type(context, value),
                        expected
                    ),
                )),
            },
            Terminator::Jump(_) | Terminator::Unreachable => {}
        }
    }
}

fn valid_type(ty: &Type) -> bool {
    match ty {
        Type::Resource(name) => !name.trim().is_empty(),
        Type::Ref { pointee, .. } => {
            !matches!(pointee.as_ref(), Type::Unit | Type::Ref { .. })
                && valid_type(pointee)
        }
        Type::Unit | Type::Bool | Type::I64 | Type::F64 | Type::String => true,
    }
}

fn local_decl(function: &Function, local: LocalId) -> Option<&LocalDecl> {
    function.locals.get(local.0 as usize)
}

fn verify_call_aliasing(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    args: &[ValueId],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: BTreeMap<LocalId, BorrowKind> = BTreeMap::new();
    for value in args {
        let Some(loan) = context.borrow_sources.get(value) else {
            continue;
        };
        if let Some(previous_kind) = seen.get(&loan.local) {
            if loan.kind == BorrowKind::Mutable || *previous_kind == BorrowKind::Mutable {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!(
                        "llamada con aliasing incompatible: más de un argumento presta el local {} y al menos uno es mut",
                        loan.local.0
                    ),
                ));
            }
        } else {
            seen.insert(loan.local, loan.kind);
        }
    }
}

struct BinaryCheck<'a> {
    op: BinaryOp,
    left: Option<&'a Type>,
    right: Option<&'a Type>,
    semantics: BinarySemantics,
}

fn verify_binary_type(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    check: BinaryCheck<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    let BinaryCheck {
        op,
        left,
        right,
        semantics,
    } = check;
    let result = match (op, left, right, semantics) {
        (
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::Integer { .. },
        ) => Some(Type::I64),
        (
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::F64),
        (
            BinaryOp::And | BinaryOp::Or,
            Some(Type::Bool),
            Some(Type::Bool),
            BinarySemantics::Boolean,
        ) => Some(Type::Bool),
        (
            BinaryOp::Equal | BinaryOp::NotEqual,
            Some(left),
            Some(right),
            BinarySemantics::Equality,
        ) if left == right && left.is_copy() && !left.is_reference() => Some(Type::Bool),
        (
            BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::IntegerComparison,
        ) => Some(Type::Bool),
        (
            BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::Bool),
        _ => None,
    };

    if result.is_none() {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "operación binaria {:?} no admite {:?} y {:?} con semántica {:?}",
                op, left, right, semantics
            ),
        ));
    }
    result
}

fn verify_owned_temporaries(
    context: &FunctionContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for block in &context.function.blocks {
        let mut defined_here = BTreeSet::new();
        let mut consumed_here = BTreeSet::new();

        for (index, instruction) in block.instructions.iter().enumerate() {
            if let Some(result) = &instruction.result {
                if result.ty.is_resource() {
                    defined_here.insert(result.id);
                }
            }

            match &instruction.kind {
                InstructionKind::Store { value, .. } => {
                    consume_owned_value(context, block.id, Some(index), *value, &mut consumed_here, diagnostics);
                }
                InstructionKind::Call { callee, args } => {
                    if let Some(signature) = context.signatures.get(callee) {
                        for (argument, (_, mode)) in args.iter().zip(&signature.params) {
                            if *mode == ParamMode::Own {
                                consume_owned_value(context, block.id, Some(index), *argument, &mut consumed_here, diagnostics);
                            }
                        }
                    }
                }
                InstructionKind::Const { .. }
                | InstructionKind::LoadCopy { .. }
                | InstructionKind::MoveOut { .. }
                | InstructionKind::Borrow { .. }
                | InstructionKind::EndBorrow { .. }
                | InstructionKind::Unary { .. }
                | InstructionKind::Binary { .. }
                | InstructionKind::Drop { .. } => {}
            }
        }

        if let Terminator::Return(Some(value)) = block.terminator {
            consume_owned_value(
                context,
                block.id,
                None,
                value,
                &mut consumed_here,
                diagnostics,
            );
        }

        for value in defined_here.difference(&consumed_here) {
            diagnostics.push(Diagnostic::at(
                context.function,
                block.id,
                None,
                format!(
                    "el temporal propietario ValueId {} no se transfiere, retorna ni destruye",
                    value.0
                ),
            ));
        }
    }
}

fn consume_owned_value(
    context: &FunctionContext<'_>,
    block: BlockId,
    instruction: Option<usize>,
    value: ValueId,
    consumed: &mut BTreeSet<ValueId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(ty) = value_type(context, value) else {
        return;
    };
    if !ty.is_resource() {
        return;
    }
    let Some(definition) = context.definitions.get(&value) else {
        return;
    };
    if definition.block != block {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            instruction,
            format!(
                "el temporal propietario ValueId {} cruza bloques; almacénelo en un local antes del salto",
                value.0
            ),
        ));
    }
    if !consumed.insert(value) {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            instruction,
            format!("el temporal propietario ValueId {} se consume más de una vez", value.0),
        ));
    }
}

fn initial_flow_state(context: &FunctionContext<'_>) -> FlowState {
    let mut locals = vec![LocalState::Uninitialized; context.function.locals.len()];
    for parameter in &context.function.params {
        if let Some(local) = context.function.locals.get(parameter.local.0 as usize) {
            let state = match parameter.mode {
                ParamMode::Read if local.ty.is_resource() => LocalState::BorrowedRead,
                ParamMode::Mut if local.ty.is_resource() => LocalState::BorrowedMut,
                ParamMode::Read | ParamMode::Mut | ParamMode::Own => LocalState::Initialized,
            };
            locals[parameter.local.0 as usize] = state;
        }
    }
    FlowState {
        locals,
        loans: BTreeMap::new(),
        incompatible_loan_merge: false,
    }
}

fn verify_flow(
    context: &FunctionContext<'_>,
    reachable: &BTreeSet<BlockId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let count = context.function.blocks.len();
    let mut inputs: Vec<Option<FlowState>> = vec![None; count];
    let mut outputs: Vec<Option<FlowState>> = vec![None; count];
    inputs[context.function.entry.0 as usize] = Some(initial_flow_state(context));

    let mut changed = true;
    let mut iterations = 0usize;
    let instruction_count = context
        .function
        .blocks
        .iter()
        .map(|block| block.instructions.len())
        .sum::<usize>();
    let iteration_limit = count
        .saturating_add(1)
        .saturating_mul(
            context
                .function
                .locals
                .len()
                .saturating_add(instruction_count)
                .saturating_add(8),
        )
        .saturating_mul(8)
        .max(64);

    while changed && iterations < iteration_limit {
        changed = false;
        iterations += 1;

        for block_id in reachable {
            let index = block_id.0 as usize;
            let Some(input) = inputs[index].clone() else {
                continue;
            };
            let block = &context.function.blocks[index];
            let output = transfer_block(context, block, input);

            if outputs[index].as_ref() != Some(&output) {
                outputs[index] = Some(output.clone());
                changed = true;
            }

            for successor in &context.successors[index] {
                if *successor == context.function.entry {
                    continue;
                }
                let successor_index = successor.0 as usize;
                let merged = match &inputs[successor_index] {
                    Some(previous) => previous.join(&output),
                    None => output.clone(),
                };
                if inputs[successor_index].as_ref() != Some(&merged) {
                    inputs[successor_index] = Some(merged);
                    changed = true;
                }
            }
        }
    }

    if changed {
        diagnostics.push(Diagnostic::function(
            context.function,
            "el análisis de flujo de la IR no alcanzó un punto fijo",
        ));
        return;
    }

    for block_id in reachable {
        let index = block_id.0 as usize;
        let Some(input) = inputs[index].clone() else {
            continue;
        };
        let block = &context.function.blocks[index];
        let output = transfer_block_checked(context, block, input, diagnostics);

        if matches!(block.terminator, Terminator::Return(_) | Terminator::Unreachable) {
            if !output.loans.is_empty() {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    "la función retorna con préstamos todavía activos",
                ));
            }
            if output.incompatible_loan_merge {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    "el conjunto de préstamos activos difiere entre caminos que se unen",
                ));
            }
            for (index, local) in context.function.locals.iter().enumerate() {
                let local_id = LocalId(index as u32);
                let mode = context.parameter_modes.get(&local_id);
                let owns_local = mode.is_none() || mode == Some(&ParamMode::Own);
                if owns_local && local.ty.is_resource() {
                    match output.locals[index] {
                        LocalState::Initialized => diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            format!("el recurso '{}' llega al retorno sin MoveOut o Drop", local.name),
                        )),
                        LocalState::MaybeInitialized => diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            format!("el recurso '{}' puede llegar vivo al retorno en algún camino", local.name),
                        )),
                        LocalState::Uninitialized
                        | LocalState::Moved
                        | LocalState::Dropped
                        | LocalState::Unavailable
                        | LocalState::BorrowedRead
                        | LocalState::BorrowedMut => {}
                    }
                }
            }
        }
    }
}

fn transfer_block(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
) -> FlowState {
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(context, instruction, &mut state, None, block.id, index);
    }
    state
}

fn transfer_block_checked(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
    diagnostics: &mut Vec<Diagnostic>,
) -> FlowState {
    if state.incompatible_loan_merge {
        diagnostics.push(Diagnostic::at(
            context.function,
            block.id,
            None,
            "los préstamos activos no coinciden entre todos los predecesores; deben finalizar antes de unir los caminos",
        ));
    }
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(
            context,
            instruction,
            &mut state,
            Some(&mut *diagnostics),
            block.id,
            index,
        );
        if let Some(value) = instruction.result.as_ref() {
            if value.ty.is_reference() && !matches!(&instruction.kind, InstructionKind::Borrow { .. }) {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    Some(index),
                    "solo Borrow puede producir valores de referencia",
                ));
            }
        }
    }
    state
}

fn transfer_instruction(
    context: &FunctionContext<'_>,
    instruction: &Instruction,
    state: &mut FlowState,
    mut diagnostics: Option<&mut Vec<Diagnostic>>,
    block: BlockId,
    index: usize,
) {
    let mut report = |message: String| {
        if let Some(target) = diagnostics.as_mut() {
            (**target).push(Diagnostic::at(context.function, block, Some(index), message));
        }
    };
    match &instruction.kind {
        InstructionKind::Const { .. } => {}
        InstructionKind::LoadCopy { local } => {
            if let Some(decl) = local_decl(context.function, *local) {
                let local_state = state.locals[local.0 as usize];
                if !local_state.is_initialized() {
                    report(format!("lectura de '{}' no inicializado o posiblemente movido", decl.name));
                }
                if state.loans.values().any(|loan| {
                    loan.local == *local && loan.kind == BorrowKind::Mutable
                }) {
                    report(format!("lectura de '{}' durante un préstamo mutable", decl.name));
                }
            }
        }
        InstructionKind::Store { local, .. } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            let local_state = state.locals[local.0 as usize];
            let mode = context.parameter_modes.get(local);
            if !decl.mutable {
                report(format!("Store sobre '{}' inmutable", decl.name));
            }
            if mode == Some(&ParamMode::Read) {
                report(format!("no se puede escribir a través del parámetro read '{}'", decl.name));
            }
            if mode == Some(&ParamMode::Mut) && decl.ty.is_resource() {
                report(format!("Store de reemplazo sobre el parámetro mut propietario '{}' requiere una operación de reemplazo con Drop explícito", decl.name));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!("no se puede escribir '{}' mientras existe un préstamo activo", decl.name));
            }
            if decl.ty.is_resource()
                && !local_state.is_definitely_uninitialized()
            {
                report(format!("el recurso '{}' debe moverse o destruirse antes de sobrescribirlo", decl.name));
            }

            if decl.ty.is_copy() && mode == Some(&ParamMode::Mut) {
                state.locals[local.0 as usize] = LocalState::BorrowedMut;
            } else if decl.ty.is_resource() && local_state == LocalState::MaybeInitialized {
                state.locals[local.0 as usize] = LocalState::MaybeInitialized;
            } else if decl.ty.is_resource() && local_state == LocalState::Initialized {
                // Invalid overwrite: keep the existing owner live so the
                // checked pass reports the overwrite and exit still sees it.
                state.locals[local.0 as usize] = LocalState::Initialized;
            } else {
                state.locals[local.0 as usize] = LocalState::Initialized;
            }
 
        }
        InstructionKind::MoveOut { local } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if !decl.ty.is_resource() {
                report(format!("MoveOut de '{}' que no es propietario", decl.name));
            }
            if context.parameter_modes.get(local).is_some_and(|mode| *mode != ParamMode::Own) {
                report(format!("no se puede mover '{}' desde un parámetro prestado", decl.name));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!("no se puede mover '{}' mientras existe un préstamo activo", decl.name));
            }
            match state.locals[local.0 as usize] {
                LocalState::Initialized => state.locals[local.0 as usize] = LocalState::Moved,
                LocalState::MaybeInitialized => report(format!("'{}' puede estar movido o sin inicializar", decl.name)),
                _ => report(format!("MoveOut de '{}' que no está inicializado", decl.name)),
            }
        }
        InstructionKind::Borrow { local, kind } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if context.parameter_modes.get(local) == Some(&ParamMode::Read)
                && *kind == BorrowKind::Mutable
            {
                report(format!("no se puede crear un préstamo mut desde el parámetro read '{}'", decl.name));
            }
            if !state.locals[local.0 as usize].is_initialized() {
                report(format!("no se puede prestar '{}' porque no está inicializado", decl.name));
            }
            let active: Vec<&Loan> = state.loans.values().filter(|loan| loan.local == *local).collect();
            match kind {
                BorrowKind::Shared if active.iter().any(|loan| loan.kind == BorrowKind::Mutable) => {
                    report(format!("préstamo read incompatible con un préstamo mut activo sobre '{}'", decl.name));
                }
                BorrowKind::Mutable if !decl.mutable => {
                    report(format!("préstamo mut sobre el local inmutable '{}'", decl.name));
                }
                BorrowKind::Mutable if !active.is_empty() => {
                    report(format!("préstamo mut no exclusivo sobre '{}'", decl.name));
                }
                _ => {}
            }
            if let Some(result) = &instruction.result {
                state.loans.insert(result.id, Loan { local: *local, kind: *kind });
            }
        }
        InstructionKind::EndBorrow { borrow } => {
            if state.loans.remove(borrow).is_none() {
                report(format!("EndBorrow de ValueId {} sin préstamo activo", borrow.0));
            }
        }
        InstructionKind::Drop { local } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if !decl.ty.is_resource() {
                report(format!("Drop de '{}' que no tiene ownership", decl.name));
            }
            if context.parameter_modes.get(local).is_some_and(|mode| *mode != ParamMode::Own) {
                report(format!("no se puede liberar '{}' porque es un parámetro prestado", decl.name));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!("no se puede liberar '{}' mientras existe un préstamo activo", decl.name));
            }
            match state.locals[local.0 as usize] {
                LocalState::Initialized => state.locals[local.0 as usize] = LocalState::Dropped,
                LocalState::MaybeInitialized => report(format!("'{}' puede estar movido o sin inicializar al liberar", decl.name)),
                _ => report(format!("liberación de '{}' sin un recurso inicializado", decl.name)),
            }
        }
        InstructionKind::Call { args, .. } => {
            for value in args {
                if matches!(value_type(context, *value), Some(Type::Ref { .. }))
                    && !state.loans.contains_key(value)
                {
                    report(format!(
                        "uso de la referencia ValueId {} después de EndBorrow o fuera de su préstamo",
                        value.0
                    ));
                }
            }
        }
        InstructionKind::Unary { .. } | InstructionKind::Binary { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: u32, ty: Type) -> Option<ValueDef> {
        Some(ValueDef {
            id: ValueId(id),
            ty,
        })
    }

    fn instruction(result: Option<ValueDef>, kind: InstructionKind) -> Instruction {
        Instruction { result, kind }
    }

    fn block(id: u32, instructions: Vec<Instruction>, terminator: Terminator) -> BasicBlock {
        BasicBlock {
            id: BlockId(id),
            instructions,
            terminator,
        }
    }

    fn local(name: &str, ty: Type, mutable: bool) -> LocalDecl {
        LocalDecl {
            name: name.into(),
            ty,
            mutable,
        }
    }

    fn function(
        name: &str,
        params: Vec<Parameter>,
        return_type: Type,
        locals: Vec<LocalDecl>,
        blocks: Vec<BasicBlock>,
    ) -> Function {
        Function {
            name: name.into(),
            params,
            return_type,
            locals,
            entry: BlockId(0),
            blocks,
        }
    }

    fn verified(function: Function) -> Result<(), Vec<Diagnostic>> {
        verify(&Module {
            functions: vec![function],
        })
    }

    fn has_error(result: Result<(), Vec<Diagnostic>>, fragment: &str) -> bool {
        result
            .err()
            .is_some_and(|errors| errors.iter().any(|error| error.message.contains(fragment)))
    }

    #[test]
    fn accepts_typed_scalar_return() {
        let function = function(
            "main",
            vec![],
            Type::I64,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    def(0, Type::I64),
                    InstructionKind::Const {
                        value: Constant::I64(42),
                    },
                )],
                Terminator::Return(Some(ValueId(0))),
            )],
        );
        assert!(verified(function).is_ok());
    }

    #[test]
    fn rejects_result_type_forgery() {
        let function = function(
            "main",
            vec![],
            Type::Bool,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    def(0, Type::Bool),
                    InstructionKind::Const {
                        value: Constant::I64(42),
                    },
                )],
                Terminator::Return(Some(ValueId(0))),
            )],
        );
        assert!(has_error(verified(function), "tipo declarado"));
    }

    #[test]
    fn rejects_non_dominating_value() {
        let function = function(
            "main",
            vec![],
            Type::I64,
            vec![],
            vec![
                block(
                    0,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![instruction(
                        def(1, Type::I64),
                        InstructionKind::Const {
                            value: Constant::I64(1),
                        },
                    )],
                    Terminator::Jump(BlockId(3)),
                ),
                block(
                    2,
                    vec![],
                    Terminator::Jump(BlockId(3)),
                ),
                block(
                    3,
                    vec![],
                    Terminator::Return(Some(ValueId(1))),
                ),
            ],
        );
        assert!(has_error(verified(function), "no está definido"));
    }

    #[test]
    fn requires_owned_parameters_to_be_destroyed() {
        let resource = Type::String;
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", resource, true)],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        assert!(has_error(verified(function), "sin MoveOut o Drop"));
    }

    #[test]
    fn accepts_move_store_and_exactly_one_drop() {
        let resource = Type::String;
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", resource.clone(), true),
                local("destination", resource, true),
            ],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::String),
                        InstructionKind::MoveOut {
                            local: LocalId(0),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Store {
                            local: LocalId(1),
                            value: ValueId(0),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(1),
                        },
                    ),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(verified(function).is_ok());
    }

    #[test]
    fn rejects_double_drop() {
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(0),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(0),
                        },
                    ),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "sin un recurso inicializado"));
    }

    #[test]
    fn rejects_mutation_while_shared_borrow_is_active() {
        let function = function(
            "change",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("replacement", Type::String, true),
            ],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Shared,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Shared,
                        },
                    ),
                    instruction(
                        def(1, Type::String),
                        InstructionKind::MoveOut {
                            local: LocalId(0),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Store {
                            local: LocalId(1),
                            value: ValueId(1),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::EndBorrow {
                            borrow: ValueId(0),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(1),
                        },
                    ),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "préstamo activo"));
    }

    #[test]
    fn rejects_borrow_sets_that_differ_at_a_join() {
        let function = function(
            "branch",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![
                block(
                    0,
                    vec![
                        instruction(
                            def(0, Type::Bool),
                            InstructionKind::Const {
                                value: Constant::Bool(true),
                            },
                        ),
                        instruction(
                            def(
                                1,
                                Type::Ref {
                                    kind: BorrowKind::Shared,
                                    pointee: Box::new(Type::String),
                                },
                            ),
                            InstructionKind::Borrow {
                                local: LocalId(0),
                                kind: BorrowKind::Shared,
                            },
                        ),
                    ],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![instruction(
                        None,
                        InstructionKind::EndBorrow {
                            borrow: ValueId(1),
                        },
                    )],
                    Terminator::Jump(BlockId(3)),
                ),
                block(
                    2,
                    vec![],
                    Terminator::Jump(BlockId(3)),
                ),
                block(3, vec![], Terminator::Return(None)),
            ],
        );
        assert!(has_error(verified(function), "préstamos activos no coinciden"));
    }

    #[test]
    fn rejects_maybe_moved_owner_after_branch() {
        let function = function(
            "branch_move",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("temporary", Type::String, true),
            ],
            vec![
                block(
                    0,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![
                        instruction(
                            def(1, Type::String),
                            InstructionKind::MoveOut {
                                local: LocalId(0),
                            },
                        ),
                        instruction(
                            None,
                            InstructionKind::Store {
                                local: LocalId(1),
                                value: ValueId(1),
                            },
                        ),
                        instruction(
                            None,
                            InstructionKind::Drop {
                                local: LocalId(1),
                            },
                        ),
                    ],
                    Terminator::Jump(BlockId(3)),
                ),
                block(2, vec![], Terminator::Jump(BlockId(3))),
                block(
                    3,
                    vec![instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(0),
                        },
                    )],
                    Terminator::Return(None),
                ),
            ],
        );
        assert!(has_error(verified(function), "puede estar movido"));
    }

    #[test]
    fn rejects_reference_use_after_end_borrow() {
        let callee = function(
            "read_text",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Read,
            }],
            Type::Unit,
            vec![local("text", Type::String, false)],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Shared,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Shared,
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::EndBorrow {
                            borrow: ValueId(0),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "read_text".into(),
                            args: vec![ValueId(0)],
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(0),
                        },
                    ),
                ],
                Terminator::Return(None),
            )],
        );
        let result = verify(&Module {
            functions: vec![callee, caller],
        });
        assert!(has_error(result, "después de EndBorrow"));
    }

    #[test]
    fn rejects_duplicate_mutable_aliases_at_call_site() {
        let callee = function(
            "mutate_both",
            vec![
                Parameter {
                    local: LocalId(0),
                    mode: ParamMode::Mut,
                },
                Parameter {
                    local: LocalId(1),
                    mode: ParamMode::Mut,
                },
            ],
            Type::Unit,
            vec![
                local("left", Type::String, true),
                local("right", Type::String, true),
            ],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Mutable,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Mutable,
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "mutate_both".into(),
                            args: vec![ValueId(0), ValueId(0)],
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::EndBorrow {
                            borrow: ValueId(0),
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(0),
                        },
                    ),
                ],
                Terminator::Return(None),
            )],
        );
        let result = verify(&Module {
            functions: vec![callee, caller],
        });
        assert!(has_error(result, "aliasing incompatible"));
    }

    #[test]
    fn requires_cleanup_before_unreachable_terminator() {
        let function = function(
            "abort_path",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", Type::String, true)],
            vec![block(0, vec![], Terminator::Unreachable)],
        );
        assert!(has_error(verified(function), "sin MoveOut o Drop"));
    }

    #[test]
    fn ownership_analysis_reaches_a_loop_fixed_point() {
        let function = function(
            "loop_move",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("temporary", Type::String, true),
            ],
            vec![
                block(0, vec![], Terminator::Jump(BlockId(1))),
                block(
                    1,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(2),
                        else_block: BlockId(3),
                    },
                ),
                block(
                    2,
                    vec![
                        instruction(
                            def(1, Type::String),
                            InstructionKind::MoveOut {
                                local: LocalId(0),
                            },
                        ),
                        instruction(
                            None,
                            InstructionKind::Store {
                                local: LocalId(1),
                                value: ValueId(1),
                            },
                        ),
                        instruction(
                            None,
                            InstructionKind::Drop {
                                local: LocalId(1),
                            },
                        ),
                    ],
                    Terminator::Jump(BlockId(1)),
                ),
                block(
                    3,
                    vec![instruction(
                        None,
                        InstructionKind::Drop {
                            local: LocalId(0),
                        },
                    )],
                    Terminator::Return(None),
                ),
            ],
        );
        assert!(has_error(verified(function), "puede estar movido"));
    }

    #[test]
    fn requires_explicit_integer_overflow_policy() {
        let function = function(
            "arithmetic",
            vec![],
            Type::I64,
            vec![],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::I64),
                        InstructionKind::Const {
                            value: Constant::I64(1),
                        },
                    ),
                    instruction(
                        def(1, Type::I64),
                        InstructionKind::Unary {
                            op: UnaryOp::Negate,
                            operand: ValueId(0),
                            integer_overflow: None,
                        },
                    ),
                ],
                Terminator::Return(Some(ValueId(1))),
            )],
        );
        assert!(has_error(verified(function), "política de overflow"));
    }

    #[test]
    fn rejects_unknown_call_contract() {
        let function = function(
            "main",
            vec![],
            Type::Unit,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    None,
                    InstructionKind::Call {
                        callee: "foreign".into(),
                        args: vec![],
                    },
                )],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "sin firma verificada"));
    }

    #[test]
    fn checks_own_call_consumes_the_owner() {
        let callee = function(
            "destroy",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("value", Type::String, true)],
            vec![block(
                0,
                vec![instruction(
                    None,
                    InstructionKind::Drop {
                        local: LocalId(0),
                    },
                )],
                Terminator::Return(None),
            )],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("value", Type::String, true)],
            vec![
                block(
                    0,
                    vec![
                        instruction(
                            def(0, Type::String),
                            InstructionKind::MoveOut {
                                local: LocalId(0),
                            },
                        ),
                        instruction(
                            None,
                            InstructionKind::Call {
                                callee: "destroy".into(),
                                args: vec![ValueId(0)],
                            },
                        ),
                    ],
                    Terminator::Return(None),
                )
            ],
        );
        assert!(verify(&Module {
            functions: vec![callee, caller],
        })
        .is_ok());
    }
}
