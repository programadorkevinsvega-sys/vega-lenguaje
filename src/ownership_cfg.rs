//! CFG explícito de ownership para la IR frontend de Vega.
//!
//! Este CFG es independiente del AST y de los generadores. El lowering
//! conserva decisiones tipadas del frontend, pero el verificador vuelve a
//! comprobar inicialización, movimiento, préstamos, uniones y limpieza.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::verified_ir::{
    FrontendBorrowContract, FrontendExpression, FrontendExpressionKind, FrontendFunction,
    FrontendPattern, FrontendStatement, FrontendStatementKind, LocalId, ParamMode, Type, ValueId,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LoanId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlacePath {
    pub local: LocalId,
    pub projections: Vec<Projection>,
}

impl PlacePath {
    pub fn root(local: LocalId) -> Self {
        Self {
            local,
            projections: Vec::new(),
        }
    }

    fn project(&self, projection: Projection) -> Self {
        let mut place = self.clone();
        place.projections.push(projection);
        place
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Projection {
    Field(String),
    /// Los índices dinámicos no se consideran disjuntos entre sí.
    DynamicIndex,
    VariantField {
        variant: String,
        index: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnershipEvent {
    Init {
        place: PlacePath,
    },
    Read {
        place: PlacePath,
    },
    Move {
        place: PlacePath,
    },
    BorrowShared {
        loan: LoanId,
        origin: PlacePath,
        holder: Option<LocalId>,
    },
    BorrowMut {
        loan: LoanId,
        origin: PlacePath,
        holder: Option<LocalId>,
    },
    EndBorrow {
        loan: LoanId,
    },
    /// Libera un préstamo titular al abandonar su ámbito. Es idempotente porque
    /// pudo haber terminado antes por liveness o no existir en esta rama.
    EndBorrowIfActive {
        loan: LoanId,
    },
    /// Drop es limpieza condicional: destruye las partes aún inicializadas.
    /// Esto permite liberar agregados después de un movimiento parcial.
    /// Drop condicional y tipado; el descriptor identifica el glue que debe resolver
    /// el layout/runtime del tipo antes de la generación de código.
    Drop {
        place: PlacePath,
        ty: Type,
    },
    AssumeVariant {
        place: PlacePath,
        variant: String,
    },
}

/// Operaciones semánticas que los backends ejecutan. Se intercalan con los
/// eventos de análisis en OwnershipInstruction para conservar el orden exacto
/// de evaluación; solo los eventos gobiernan el estado de ownership.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnershipOperation {
    Declare {
        local: LocalId,
        value: ValueId,
    },
    AssignLocal {
        local: LocalId,
        value: ValueId,
    },
    /// Transfiere un payload de patrón (p. ej. Ok(value)) a su binding local.
    BindPattern {
        source: PlacePath,
        local: LocalId,
    },
    AssignPlace {
        target: ValueId,
        value: ValueId,
    },
    /// Ejecuta una llamada ya resuelta por el frontend, después de evaluar
    /// receptor y argumentos y de emitir sus movimientos/préstamos.
    Invoke {
        call: ValueId,
    },
    Evaluate(ValueId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnershipInstruction {
    Event(OwnershipEvent),
    Operation(OwnershipOperation),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnershipBlock {
    pub id: u32,
    /// Secuencia única: los efectos de ownership y las operaciones que los
    /// materializan conservan el orden de evaluación del programa fuente.
    pub instructions: Vec<OwnershipInstruction>,
    pub terminator: OwnershipTerminator,
}

impl OwnershipBlock {
    pub fn events(&self) -> impl Iterator<Item = &OwnershipEvent> {
        self.instructions
            .iter()
            .filter_map(|instruction| match instruction {
                OwnershipInstruction::Event(event) => Some(event),
                OwnershipInstruction::Operation(_) => None,
            })
    }

    pub fn operations(&self) -> impl Iterator<Item = &OwnershipOperation> {
        self.instructions
            .iter()
            .filter_map(|instruction| match instruction {
                OwnershipInstruction::Operation(operation) => Some(operation),
                OwnershipInstruction::Event(_) => None,
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnershipTerminator {
    Jump(u32),
    Branch {
        condition: ValueId,
        then_block: u32,
        else_block: u32,
    },
    Match {
        scrutinee: ValueId,
        arms: Vec<(FrontendPattern, u32)>,
        otherwise: u32,
    },
    ForNext {
        iterable: ValueId,
        pattern: FrontendPattern,
        mutable: bool,
        body: u32,
        exit: u32,
    },
    Try {
        operand: ValueId,
        /// ValueId produced by this `?` expression. Keeping the result identity
        /// on the verified CFG edge prevents backends from rescanning frontend
        /// expressions to rediscover which value belongs to this terminator.
        result: ValueId,
        error_conversion: Option<crate::verified_ir::FrontendFromConversion>,
        success: u32,
        error: u32,
    },
    Return(Option<ValueId>),
    /// La ruta de error de ? sale después de completar la limpieza de ownership.
    Propagate {
        operand: ValueId,
        /// Result value whose Err payload is transferred by this early return.
        /// This is paired with `Try::result` by CFG verification.
        result: ValueId,
        error_conversion: Option<crate::verified_ir::FrontendFromConversion>,
    },
    Unreachable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnershipCfg {
    pub entry: u32,
    pub blocks: Vec<OwnershipBlock>,
}

#[derive(Clone, Debug)]
struct PersistentLoan {
    id: LoanId,
    holder: LocalId,
    block: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaceState {
    Uninitialized,
    Initialized,
    Moved,
    Dropped,
    Maybe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoanKind {
    Shared,
    Mutable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ActiveLoan {
    origins: BTreeSet<PlacePath>,
    kind: LoanKind,
    holder: Option<LocalId>,
    /// IDs creados en ramas distintas que convergieron en la misma vista.
    ids: BTreeSet<LoanId>,
}

#[derive(Clone, Copy)]
struct LoanRequest<'a> {
    id: LoanId,
    origin: &'a PlacePath,
    holder: Option<LocalId>,
    kind: LoanKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct FlowState {
    places: BTreeMap<PlacePath, PlaceState>,
    loans: BTreeMap<LoanId, ActiveLoan>,
    variants: BTreeMap<PlacePath, String>,
    incompatible_loans: bool,
}

impl FlowState {
    fn root_state(&self, local: LocalId) -> PlaceState {
        self.places
            .get(&PlacePath::root(local))
            .copied()
            .unwrap_or(PlaceState::Uninitialized)
    }

    fn state_of(&self, place: &PlacePath) -> PlaceState {
        if let Some(state) = self.places.get(place) {
            return *state;
        }
        self.root_state(place.local)
    }

    fn join(&self, other: &Self) -> Self {
        let mut places = BTreeMap::new();
        let mut keys = BTreeSet::new();
        keys.extend(self.places.keys().cloned());
        keys.extend(other.places.keys().cloned());

        for key in keys {
            let left = self.places.get(&key).copied().unwrap_or_else(|| {
                if key.projections.is_empty() {
                    PlaceState::Uninitialized
                } else {
                    self.root_state(key.local)
                }
            });
            let right = other.places.get(&key).copied().unwrap_or_else(|| {
                if key.projections.is_empty() {
                    PlaceState::Uninitialized
                } else {
                    other.root_state(key.local)
                }
            });
            places.insert(key, join_place_state(left, right));
        }

        let mut variants = BTreeMap::new();
        for (place, variant) in &self.variants {
            if other.variants.get(place) == Some(variant) {
                variants.insert(place.clone(), variant.clone());
            }
        }

        // Fusiona IDs comunes. IDs distintos solo convergen cuando existe
        // exactamente un préstamo por camino con el mismo titular y modo.
        let mut loans = BTreeMap::new();
        let mut unmatched_left = Vec::new();
        let mut unmatched_right = Vec::new();
        let mut incompatible_loans = self.incompatible_loans || other.incompatible_loans;

        for (id, left) in &self.loans {
            if let Some(right) = other.loans.get(id) {
                if left.kind == right.kind && left.holder == right.holder {
                    let mut merged = left.clone();
                    merged.origins.extend(right.origins.iter().cloned());
                    merged.ids.extend(right.ids.iter().copied());
                    loans.insert(*id, merged);
                } else {
                    incompatible_loans = true;
                    loans.insert(*id, left.clone());
                }
            } else {
                unmatched_left.push((*id, left.clone()));
            }
        }
        for (id, right) in &other.loans {
            if !self.loans.contains_key(id) {
                unmatched_right.push((*id, right.clone()));
            }
        }

        let mut paired_right = BTreeSet::new();
        for (left_id, left) in &unmatched_left {
            let Some(holder) = left.holder else {
                incompatible_loans = true;
                loans.insert(*left_id, left.clone());
                continue;
            };
            let left_count = unmatched_left
                .iter()
                .filter(|(_, candidate)| {
                    candidate.holder == Some(holder) && candidate.kind == left.kind
                })
                .count();
            let candidates: Vec<_> = unmatched_right
                .iter()
                .enumerate()
                .filter(|(index, (_, right))| {
                    !paired_right.contains(index)
                        && right.holder == Some(holder)
                        && right.kind == left.kind
                })
                .collect();

            if left_count == 1 && candidates.len() == 1 {
                let (right_index, (right_id, right)) = candidates[0];
                paired_right.insert(right_index);
                let mut merged = left.clone();
                merged.origins.extend(right.origins.iter().cloned());
                merged.ids.extend(right.ids.iter().copied());
                loans.insert((*left_id).min(*right_id), merged);
            } else {
                incompatible_loans = true;
                loans.insert(*left_id, left.clone());
            }
        }

        for (index, (right_id, right)) in unmatched_right.iter().enumerate() {
            if !paired_right.contains(&index) {
                incompatible_loans = true;
                loans.entry(*right_id).or_insert_with(|| right.clone());
            }
        }

        Self {
            places,
            loans,
            variants,
            incompatible_loans,
        }
    }

    fn contains_loan(&self, id: LoanId) -> bool {
        self.loans.values().any(|loan| loan.ids.contains(&id))
    }

    fn remove_loan(&mut self, id: LoanId) -> Option<ActiveLoan> {
        let key = self
            .loans
            .iter()
            .find_map(|(key, loan)| loan.ids.contains(&id).then_some(*key))?;
        self.loans.remove(&key)
    }
}

fn join_place_state(left: PlaceState, right: PlaceState) -> PlaceState {
    if left == right {
        return left;
    }
    let left_clean = matches!(
        left,
        PlaceState::Uninitialized | PlaceState::Moved | PlaceState::Dropped
    );
    let right_clean = matches!(
        right,
        PlaceState::Uninitialized | PlaceState::Moved | PlaceState::Dropped
    );
    if left_clean && right_clean {
        PlaceState::Dropped
    } else {
        PlaceState::Maybe
    }
}

struct Builder<'a> {
    function: &'a FrontendFunction,
    functions: &'a [FrontendFunction],
    borrow_contracts: &'a [FrontendBorrowContract],
    from_conversions: &'a [crate::verified_ir::FrontendFromConversion],
    cfg: OwnershipCfg,
    current: Option<u32>,
    scopes: Vec<Vec<LocalId>>,
    loops: Vec<LoopTargets>,
    next_loan: u32,
    persistent_loans: Vec<PersistentLoan>,
    holder_loan_ids: BTreeMap<LocalId, LoanId>,
    view_origins: BTreeMap<LocalId, BTreeSet<PlacePath>>,
    temporary_values: BTreeMap<ValueId, LocalId>,
    edge_cleanup_blocks: BTreeMap<(u32, u32), u32>,
    errors: Vec<String>,
}

#[derive(Clone)]
struct LoopTargets {
    break_block: u32,
    continue_block: u32,
    cleanup_depth: usize,
    end_loans: Vec<LoanId>,
}

fn persistent_borrow_kind(expression: &FrontendExpression) -> crate::verified_ir::BorrowKind {
    match &expression.ty {
        Type::Ref { kind, .. } => *kind,
        _ if expression.access == crate::verified_ir::FrontendAccess::Mut => {
            crate::verified_ir::BorrowKind::Mutable
        }
        _ => crate::verified_ir::BorrowKind::Shared,
    }
}

impl<'a> Builder<'a> {
    fn new(
        function: &'a FrontendFunction,
        functions: &'a [FrontendFunction],
        borrow_contracts: &'a [FrontendBorrowContract],
        from_conversions: &'a [crate::verified_ir::FrontendFromConversion],
    ) -> Self {
        let mut builder = Self {
            function,
            functions,
            borrow_contracts,
            from_conversions,
            cfg: OwnershipCfg::default(),
            current: None,
            scopes: vec![Vec::new()],
            loops: Vec::new(),
            next_loan: 0,
            persistent_loans: Vec::new(),
            holder_loan_ids: BTreeMap::new(),
            view_origins: BTreeMap::new(),
            temporary_values: function.temporary_values.iter().copied().collect(),
            edge_cleanup_blocks: BTreeMap::new(),
            errors: Vec::new(),
        };
        let entry = builder.new_block();
        builder.cfg.entry = entry;
        builder.current = Some(entry);
        // Los parámetros empiezan inicializados en el estado de entrada
        // del verificador. No emitimos Init de nuevo: hacerlo ocultaría una
        // sobrescritura accidental de un recurso propietario ya vivo.
        for parameter in &function.params {
            if parameter.mode == ParamMode::Own {
                builder.scopes[0].push(parameter.local);
            }
        }
        builder
    }

    fn new_block(&mut self) -> u32 {
        let id = self.cfg.blocks.len() as u32;
        self.cfg.blocks.push(OwnershipBlock {
            id,
            instructions: Vec::new(),
            terminator: OwnershipTerminator::Unreachable,
        });
        id
    }

    fn error_conversion_for(
        &self,
        operand: ValueId,
    ) -> Option<crate::verified_ir::FrontendFromConversion> {
        let source = match &self.expression(operand)?.ty {
            Type::Vega { head, args, .. } if head == "Result" => args.get(1)?,
            _ => return None,
        };
        let destination = match &self.function.return_type {
            Type::Vega { head, args, .. } if head == "Result" => args.get(1)?,
            _ => return None,
        };
        if source == destination {
            return None;
        }
        let mut matching = self.from_conversions.iter().filter(|conversion| {
            &conversion.source == source && &conversion.destination == destination
        });
        let conversion = matching.next()?.clone();
        matching.next().is_none().then_some(conversion)
    }

    fn emit(&mut self, event: OwnershipEvent) {
        if let Some(block) = self.current {
            self.cfg.blocks[block as usize]
                .instructions
                .push(OwnershipInstruction::Event(event));
        }
    }

    fn emit_operation(&mut self, operation: OwnershipOperation) {
        if let Some(block) = self.current {
            self.cfg.blocks[block as usize]
                .instructions
                .push(OwnershipInstruction::Operation(operation));
        }
    }

    fn terminate(&mut self, terminator: OwnershipTerminator) {
        if let Some(block) = self.current.take() {
            self.cfg.blocks[block as usize].terminator = terminator;
        }
    }

    fn jump_to(&mut self, target: u32) {
        self.terminate(OwnershipTerminator::Jump(target));
    }

    fn lower(mut self) -> Result<OwnershipCfg, Vec<String>> {
        let body = self.function.body.clone();
        self.lower_statements(&body);
        if self.current.is_some() {
            self.cleanup_from(0);
            self.terminate(OwnershipTerminator::Return(None));
        }

        self.insert_last_use_end_borrows();
        self.prune_unreachable_blocks();
        if self.errors.is_empty() {
            Ok(self.cfg)
        } else {
            Err(self.errors)
        }
    }

    fn lower_statements(&mut self, statements: &[FrontendStatement]) {
        for statement in statements {
            if self.current.is_none() {
                break;
            }
            self.lower_statement(statement);
        }
    }

    fn lower_scope(&mut self, statements: &[FrontendStatement], extra_locals: &[LocalId]) {
        self.scopes.push(extra_locals.to_vec());
        self.lower_statements(statements);
        if self.current.is_some() {
            let depth = self.scopes.len() - 1;
            self.cleanup_from(depth);
        }
        self.scopes.pop();
    }

    /// Cierra los préstamos de iteradores de todos los bucles activos cuando
    /// un camino abandona la función. La ruta normal conserva cada préstamo
    /// hasta el bloque de salida de su bucle.
    fn end_active_loop_loans(&mut self) {
        let mut seen = BTreeSet::new();
        let loans: Vec<LoanId> = self
            .loops
            .iter()
            .rev()
            .flat_map(|targets| targets.end_loans.iter().rev().copied())
            .filter(|loan| seen.insert(*loan))
            .collect();
        for loan in loans {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
    }

    fn cleanup_from(&mut self, depth: usize) {
        let cleanup: Vec<LocalId> = self
            .scopes
            .iter()
            .skip(depth)
            .rev()
            .flat_map(|scope| scope.iter().rev().copied())
            .collect();

        // Las vistas locales terminan antes de destruir cualquier origen que
        // pueda estar en los mismos ámbitos que abandonamos.
        let mut ended = BTreeSet::new();
        for holder in &cleanup {
            if let Some(loan) = self.holder_loan_ids.get(holder).copied() {
                if ended.insert(loan) {
                    self.emit(OwnershipEvent::EndBorrowIfActive { loan });
                }
            }
        }

        for local in cleanup {
            if let Some(decl) = self
                .function
                .locals
                .get(local.0 as usize)
                .filter(|decl| decl.ty.is_resource())
            {
                self.emit(OwnershipEvent::Drop {
                    place: PlacePath::root(local),
                    ty: decl.ty.clone(),
                });
            }
        }
    }

    fn lower_statement(&mut self, statement: &FrontendStatement) {
        match &statement.kind {
            FrontendStatementKind::Declare { local, value } => {
                let temporary = self.eval_expression_preserving(*value);
                if let Some(temporary) = temporary {
                    self.emit(OwnershipEvent::Move {
                        place: PlacePath::root(temporary),
                    });
                }
                self.emit(OwnershipEvent::Init {
                    place: PlacePath::root(*local),
                });
                if self
                    .expression(*value)
                    .is_some_and(|expr| expr.ty.is_reference())
                {
                    self.start_persistent_view(*local, *value);
                }
                if let Some(scope) = self.scopes.last_mut() {
                    scope.push(*local);
                }
                self.emit_operation(OwnershipOperation::Declare {
                    local: *local,
                    value: *value,
                });
            }
            FrontendStatementKind::AssignLocal { local, value } => {
                let temporary = self.eval_expression_preserving(*value);
                if let Some(previous) = self.holder_loan_ids.remove(local) {
                    self.emit(OwnershipEvent::EndBorrowIfActive { loan: previous });
                }
                self.view_origins.remove(local);
                if let Some(decl) = self
                    .function
                    .locals
                    .get(local.0 as usize)
                    .filter(|decl| decl.ty.is_resource())
                {
                    self.emit(OwnershipEvent::Drop {
                        place: PlacePath::root(*local),
                        ty: decl.ty.clone(),
                    });
                }
                if let Some(temporary) = temporary {
                    self.emit(OwnershipEvent::Move {
                        place: PlacePath::root(temporary),
                    });
                }
                self.emit(OwnershipEvent::Init {
                    place: PlacePath::root(*local),
                });
                if self
                    .expression(*value)
                    .is_some_and(|expr| expr.ty.is_reference())
                {
                    self.start_persistent_view(*local, *value);
                }
                self.emit_operation(OwnershipOperation::AssignLocal {
                    local: *local,
                    value: *value,
                });
            }
            FrontendStatementKind::AssignPlace { target, value } => {
                let temporary = self.eval_expression_preserving(*value);
                if let Some(place) = self.place_of(*target) {
                    if let Some(temporary) = temporary {
                        self.emit(OwnershipEvent::Move {
                            place: PlacePath::root(temporary),
                        });
                    }
                    if let Some(ty) = self
                        .expression(*target)
                        .map(|expr| expr.ty.clone())
                        .filter(Type::is_resource)
                    {
                        self.emit(OwnershipEvent::Drop {
                            place: place.clone(),
                            ty,
                        });
                    }
                    self.emit(OwnershipEvent::Init { place });
                    self.emit_operation(OwnershipOperation::AssignPlace {
                        target: *target,
                        value: *value,
                    });
                } else {
                    self.errors.push(format!(
                        "asignación a lugar no representable en ownership CFG: ValueId {}",
                        target.0
                    ));
                }
            }
            FrontendStatementKind::Return(value) => {
                if let Some(value) = value {
                    if let Some(temporary) = self.eval_expression_preserving(*value) {
                        self.emit(OwnershipEvent::Move {
                            place: PlacePath::root(temporary),
                        });
                    }
                }
                self.end_active_loop_loans();
                self.cleanup_from(0);
                self.terminate(OwnershipTerminator::Return(*value));
            }
            FrontendStatementKind::If {
                branches,
                else_body,
            } => {
                self.lower_if(branches, else_body.as_deref());
            }
            FrontendStatementKind::While { condition, body } => {
                self.lower_while(*condition, body);
            }
            FrontendStatementKind::For {
                pattern,
                mutable,
                iterable,
                body,
            } => {
                self.lower_for(pattern, *mutable, *iterable, body);
            }
            FrontendStatementKind::Match { scrutinee, arms } => {
                self.lower_match(*scrutinee, arms);
            }
            FrontendStatementKind::Break => {
                if let Some(targets) = self.loops.last().cloned() {
                    self.cleanup_from(targets.cleanup_depth);
                    self.terminate(OwnershipTerminator::Jump(targets.break_block));
                } else {
                    self.errors
                        .push("break fuera de un bucle en ownership CFG".to_string());
                    self.terminate(OwnershipTerminator::Unreachable);
                }
            }
            FrontendStatementKind::Continue => {
                if let Some(targets) = self.loops.last().cloned() {
                    self.cleanup_from(targets.cleanup_depth);
                    self.terminate(OwnershipTerminator::Jump(targets.continue_block));
                } else {
                    self.errors
                        .push("continue fuera de un bucle en ownership CFG".to_string());
                    self.terminate(OwnershipTerminator::Unreachable);
                }
            }
            FrontendStatementKind::Evaluate(value) => {
                self.eval_expression(*value);
                self.emit_operation(OwnershipOperation::Evaluate(*value));
            }
        }
    }

    fn lower_if(
        &mut self,
        branches: &[(ValueId, Vec<FrontendStatement>)],
        else_body: Option<&[FrontendStatement]>,
    ) {
        if branches.is_empty() {
            if let Some(body) = else_body {
                self.lower_scope(body, &[]);
            }
            return;
        }
        let merge = self.new_block();
        let mut test_block = self.current.take().expect("if necesita bloque actual");
        let mut merge_has_predecessor = false;

        for (condition, body) in branches {
            self.current = Some(test_block);
            self.eval_expression(*condition);
            let then_block = self.new_block();
            let next_test = self.new_block();
            self.terminate(OwnershipTerminator::Branch {
                condition: *condition,
                then_block,
                else_block: next_test,
            });

            self.current = Some(then_block);
            self.lower_scope(body, &[]);
            if self.current.is_some() {
                self.jump_to(merge);
                merge_has_predecessor = true;
            }
            test_block = next_test;
        }

        self.current = Some(test_block);
        if let Some(body) = else_body {
            self.lower_scope(body, &[]);
            if self.current.is_some() {
                self.jump_to(merge);
                merge_has_predecessor = true;
            }
        } else {
            self.jump_to(merge);
            merge_has_predecessor = true;
        }

        self.current = if merge_has_predecessor {
            Some(merge)
        } else {
            None
        };
    }

    fn lower_while(&mut self, condition: ValueId, body: &[FrontendStatement]) {
        let condition_block = self.new_block();
        let body_block = self.new_block();
        let exit_block = self.new_block();
        self.jump_to(condition_block);

        self.current = Some(condition_block);
        self.eval_expression(condition);
        self.terminate(OwnershipTerminator::Branch {
            condition,
            then_block: body_block,
            else_block: exit_block,
        });

        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: condition_block,
            cleanup_depth: self.scopes.len(),
            end_loans: Vec::new(),
        });
        self.current = Some(body_block);
        self.lower_scope(body, &[]);
        if self.current.is_some() {
            self.jump_to(condition_block);
        }
        self.loops.pop();
        self.current = Some(exit_block);
    }

    fn lower_for(
        &mut self,
        pattern: &FrontendPattern,
        mutable: bool,
        iterable: ValueId,
        body: &[FrontendStatement],
    ) {
        let iterable_temporary = self.eval_expression_preserving(iterable);
        let iterator_loan = self.place_of(iterable).map(|origin| {
            let loan = self.new_loan();
            if mutable {
                self.emit(OwnershipEvent::BorrowMut {
                    loan,
                    origin,
                    holder: None,
                });
            } else {
                self.emit(OwnershipEvent::BorrowShared {
                    loan,
                    origin,
                    holder: None,
                });
            }
            loan
        });
        let condition_block = self.new_block();
        let body_block = self.new_block();
        let exit_block = self.new_block();
        self.jump_to(condition_block);

        self.current = Some(condition_block);
        self.terminate(OwnershipTerminator::ForNext {
            iterable,
            pattern: pattern.clone(),
            mutable,
            body: body_block,
            exit: exit_block,
        });

        let mut bound = Vec::new();
        collect_pattern_bindings(pattern, &mut bound);
        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: condition_block,
            cleanup_depth: self.scopes.len(),
            end_loans: iterator_loan.into_iter().collect(),
        });
        self.current = Some(body_block);
        for local in &bound {
            self.emit(OwnershipEvent::Init {
                place: PlacePath::root(*local),
            });
        }
        self.lower_scope(body, &bound);
        if self.current.is_some() {
            self.jump_to(condition_block);
        }
        self.loops.pop();
        self.current = Some(exit_block);
        if let Some(loan) = iterator_loan {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
        if let Some(local) = iterable_temporary {
            if let Some(ty) = self
                .function
                .locals
                .get(local.0 as usize)
                .map(|decl| decl.ty.clone())
            {
                self.emit(OwnershipEvent::Drop {
                    place: PlacePath::root(local),
                    ty,
                });
            }
            if let Some(scope) = self.scopes.last_mut() {
                scope.retain(|candidate| *candidate != local);
            }
        }
    }

    fn lower_match(
        &mut self,
        scrutinee: ValueId,
        arms: &[(FrontendPattern, Vec<FrontendStatement>)],
    ) {
        let scrutinee_temporary = self.eval_expression_preserving(scrutinee);
        if arms.is_empty() {
            self.cleanup_from(0);
            self.terminate(OwnershipTerminator::Unreachable);
            return;
        }
        let merge = self.new_block();
        let arm_blocks: Vec<u32> = arms.iter().map(|_| self.new_block()).collect();
        let fallback = self.new_block();
        self.terminate(OwnershipTerminator::Match {
            scrutinee,
            arms: arms
                .iter()
                .zip(&arm_blocks)
                .map(|((pattern, _), block)| (pattern.clone(), *block))
                .collect(),
            otherwise: fallback,
        });

        let scrutinee_place = self.place_of(scrutinee);
        let mut merge_has_predecessor = false;
        for ((pattern, body), block) in arms.iter().zip(arm_blocks) {
            self.current = Some(block);
            let mut bound = Vec::new();
            collect_pattern_bindings(pattern, &mut bound);
            self.lower_pattern_ownership(pattern, scrutinee_place.clone());
            self.lower_scope(body, &bound);
            if self.current.is_some() {
                self.jump_to(merge);
                merge_has_predecessor = true;
            }
        }

        self.current = Some(fallback);
        self.end_active_loop_loans();
        self.cleanup_from(0);
        self.terminate(OwnershipTerminator::Unreachable);

        self.current = if merge_has_predecessor {
            Some(merge)
        } else {
            None
        };
        if self.current.is_some() {
            if let Some(local) = scrutinee_temporary {
                if let Some(ty) = self
                    .function
                    .locals
                    .get(local.0 as usize)
                    .map(|decl| decl.ty.clone())
                {
                    self.emit(OwnershipEvent::Drop {
                        place: PlacePath::root(local),
                        ty,
                    });
                }
                if let Some(scope) = self.scopes.last_mut() {
                    scope.retain(|candidate| *candidate != local);
                }
            }
        }
    }

    fn lower_pattern_ownership(&mut self, pattern: &FrontendPattern, source: Option<PlacePath>) {
        match pattern {
            FrontendPattern::Bind(local) => {
                let mut moved_source = None;
                if let Some(place) = source {
                    let copy = self
                        .function
                        .locals
                        .get(local.0 as usize)
                        .is_some_and(|decl| decl.ty.is_copy());
                    if copy {
                        self.emit(OwnershipEvent::Read { place });
                    } else {
                        self.emit(OwnershipEvent::Move {
                            place: place.clone(),
                        });
                        moved_source = Some(place);
                    }
                }
                self.emit(OwnershipEvent::Init {
                    place: PlacePath::root(*local),
                });
                if let Some(source) = moved_source {
                    self.emit_operation(OwnershipOperation::BindPattern {
                        source,
                        local: *local,
                    });
                }
            }
            FrontendPattern::Variant { name, args } => {
                if let Some(place) = source {
                    self.emit(OwnershipEvent::AssumeVariant {
                        place: place.clone(),
                        variant: name.clone(),
                    });
                    for (index, argument) in args.iter().enumerate() {
                        let field = place.project(Projection::VariantField {
                            variant: name.clone(),
                            index: index as u32,
                        });
                        self.lower_pattern_ownership(argument, Some(field));
                    }
                } else {
                    for argument in args {
                        self.lower_pattern_ownership(argument, None);
                    }
                }
            }
            FrontendPattern::Wildcard
            | FrontendPattern::Bool(_)
            | FrontendPattern::I64(_)
            | FrontendPattern::F64Bits(_)
            | FrontendPattern::String(_) => {}
        }
    }

    fn eval_expression(&mut self, id: ValueId) {
        let mut temporary_loans = Vec::new();
        let mut temporary_drops = Vec::new();
        self.eval_expression_inner(id, &mut temporary_loans, &mut temporary_drops, None);
        for loan in temporary_loans.into_iter().rev() {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
        for (local, ty) in temporary_drops.into_iter().rev() {
            self.emit(OwnershipEvent::Drop {
                place: PlacePath::root(local),
                ty,
            });
        }
    }

    fn eval_expression_preserving(&mut self, id: ValueId) -> Option<LocalId> {
        let mut temporary_loans = Vec::new();
        let mut temporary_drops = Vec::new();
        self.eval_expression_inner(id, &mut temporary_loans, &mut temporary_drops, Some(id));
        for loan in temporary_loans.into_iter().rev() {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
        let preserved = self.temporary_values.get(&id).copied();
        for (local, ty) in temporary_drops.into_iter().rev() {
            if Some(local) != preserved {
                self.emit(OwnershipEvent::Drop {
                    place: PlacePath::root(local),
                    ty,
                });
            }
        }
        if let Some(local) = preserved {
            if let Some(scope) = self.scopes.last_mut() {
                scope.push(local);
            }
        }
        preserved
    }

    fn eval_expression_inner(
        &mut self,
        id: ValueId,
        temporary_loans: &mut Vec<LoanId>,
        temporary_drops: &mut Vec<(LocalId, Type)>,
        preserve_value: Option<ValueId>,
    ) {
        let Some(expression) = self.expression(id).cloned() else {
            self.errors
                .push(format!("ValueId {} inexistente en ownership CFG", id.0));
            return;
        };
        match &expression.kind {
            FrontendExpressionKind::Local(_) | FrontendExpressionKind::Field { .. } => {
                if let Some(place) = self.place_of(id) {
                    self.emit_access(&expression, place, temporary_loans);
                } else {
                    self.errors
                        .push(format!("lugar no representable para ValueId {}", id.0));
                }
            }
            FrontendExpressionKind::Index { index, .. } => {
                self.eval_expression_inner(*index, temporary_loans, temporary_drops, None);
                if let Some(place) = self.place_of(id) {
                    self.emit_access(&expression, place, temporary_loans);
                } else {
                    self.errors.push(format!(
                        "índice sobre lugar no representable para ValueId {}",
                        id.0
                    ));
                }
            }
            FrontendExpressionKind::Unary { operand, .. }
            | FrontendExpressionKind::Await(operand) => {
                self.eval_expression_inner(*operand, temporary_loans, temporary_drops, None);
            }
            FrontendExpressionKind::Try(operand) => {
                self.eval_expression_inner(*operand, temporary_loans, temporary_drops, None);
                let error_conversion = self.error_conversion_for(*operand);
                let success = self.new_block();
                let error = self.new_block();
                self.terminate(OwnershipTerminator::Try {
                    operand: *operand,
                    result: id,
                    error_conversion: error_conversion.clone(),
                    success,
                    error,
                });

                self.current = Some(error);
                for loan in temporary_loans.iter().rev() {
                    self.emit(OwnershipEvent::EndBorrow { loan: *loan });
                }
                // ? abandona también los bucles envolventes. Primero cierra
                // sus préstamos de iterable; después pueden destruirse los
                // temporales y los locales de los ámbitos abandonados.
                self.end_active_loop_loans();
                for (local, ty) in temporary_drops.iter().rev() {
                    self.emit(OwnershipEvent::Drop {
                        place: PlacePath::root(*local),
                        ty: ty.clone(),
                    });
                }
                self.cleanup_from(0);
                self.terminate(OwnershipTerminator::Propagate {
                    operand: *operand,
                    result: id,
                    error_conversion,
                });
                self.current = Some(success);
            }
            FrontendExpressionKind::Binary { left, right, .. } => {
                self.eval_expression_inner(*left, temporary_loans, temporary_drops, None);
                self.eval_expression_inner(*right, temporary_loans, temporary_drops, None);
            }
            FrontendExpressionKind::Call {
                callee, arguments, ..
            } => {
                match callee {
                    crate::verified_ir::FrontendCallable::Named(_) => {}
                    crate::verified_ir::FrontendCallable::Value(value) => {
                        self.eval_expression_inner(*value, temporary_loans, temporary_drops, None)
                    }
                    crate::verified_ir::FrontendCallable::Method { receiver, .. } => self
                        .eval_expression_inner(*receiver, temporary_loans, temporary_drops, None),
                }
                for argument in arguments {
                    self.eval_expression_inner(*argument, temporary_loans, temporary_drops, None);
                }
                // La llamada forma parte del orden de evaluación. Los eventos
                // Move/Borrow de argumentos quedan antes y la inicialización
                // del temporal de resultado queda después de Invoke.
                self.emit_operation(OwnershipOperation::Invoke { call: id });
            }
            FrontendExpressionKind::Lambda { body, .. } => {
                self.eval_expression_inner(*body, temporary_loans, temporary_drops, None)
            }
            FrontendExpressionKind::List(items) => {
                for item in items {
                    self.eval_expression_inner(*item, temporary_loans, temporary_drops, None);
                }
            }
            FrontendExpressionKind::Map(items) => {
                for (key, value) in items {
                    self.eval_expression_inner(*key, temporary_loans, temporary_drops, None);
                    self.eval_expression_inner(*value, temporary_loans, temporary_drops, None);
                }
            }
            FrontendExpressionKind::Bool(_)
            | FrontendExpressionKind::I64(_)
            | FrontendExpressionKind::F64Bits(_)
            | FrontendExpressionKind::String(_)
            | FrontendExpressionKind::Symbol(_) => {}
        }

        if let Some(local) = self.temporary_values.get(&id).copied() {
            let Some(decl) = self.function.locals.get(local.0 as usize) else {
                self.errors.push(format!(
                    "temporal propietario inexistente para ValueId {}",
                    id.0
                ));
                return;
            };
            let ty = decl.ty.clone();
            self.emit(OwnershipEvent::Init {
                place: PlacePath::root(local),
            });
            if preserve_value != Some(id) {
                self.emit_access(&expression, PlacePath::root(local), temporary_loans);
            }
            temporary_drops.push((local, ty));
        }
    }

    fn emit_access(
        &mut self,
        expression: &FrontendExpression,
        place: PlacePath,
        temporary_loans: &mut Vec<LoanId>,
    ) {
        use crate::verified_ir::FrontendAccess;
        match expression.access {
            FrontendAccess::Own if !expression.ty.is_copy() => {
                self.emit(OwnershipEvent::Move { place });
            }
            FrontendAccess::Mut => {
                let loan = self.new_loan();
                self.emit(OwnershipEvent::BorrowMut {
                    loan,
                    origin: place,
                    holder: None,
                });
                temporary_loans.push(loan);
            }
            FrontendAccess::Read if expression.ty.is_resource() => {
                let loan = self.new_loan();
                self.emit(OwnershipEvent::BorrowShared {
                    loan,
                    origin: place,
                    holder: None,
                });
                temporary_loans.push(loan);
            }
            FrontendAccess::Read | FrontendAccess::Own => {
                self.emit(OwnershipEvent::Read { place });
            }
        }
    }

    fn new_loan(&mut self) -> LoanId {
        let id = LoanId(self.next_loan);
        self.next_loan += 1;
        id
    }

    fn start_persistent_view(&mut self, holder: LocalId, value: ValueId) {
        let Some(origin) = self.borrow_origin(value) else {
            self.errors.push(format!(
                "no se puede demostrar el origen del préstamo que inicializa '{}'",
                self.function
                    .locals
                    .get(holder.0 as usize)
                    .map_or("?", |local| local.name.as_str())
            ));
            return;
        };
        // Cada asignación de una vista crea una nueva generación. No se
        // reutiliza el LoanId de una generación anterior.
        if let Some(previous) = self.holder_loan_ids.remove(&holder) {
            self.emit(OwnershipEvent::EndBorrowIfActive { loan: previous });
        }
        self.view_origins.remove(&holder);

        let Some(expression) = self.expression(value) else {
            self.errors.push(format!(
                "ValueId {} inexistente al crear una vista persistente",
                value.0
            ));
            return;
        };
        let kind = persistent_borrow_kind(expression);
        let loan = self.new_loan();
        self.holder_loan_ids.insert(holder, loan);
        match kind {
            crate::verified_ir::BorrowKind::Shared => self.emit(OwnershipEvent::BorrowShared {
                loan,
                origin: origin.clone(),
                holder: Some(holder),
            }),
            crate::verified_ir::BorrowKind::Mutable => self.emit(OwnershipEvent::BorrowMut {
                loan,
                origin: origin.clone(),
                holder: Some(holder),
            }),
        }
        if let Some(block) = self.current {
            self.persistent_loans.push(PersistentLoan {
                id: loan,
                holder,
                block,
            });
        }
        self.view_origins.entry(holder).or_default().insert(origin);
    }

    fn borrow_origin(&self, id: ValueId) -> Option<PlacePath> {
        let expression = self.expression(id)?;
        match &expression.kind {
            FrontendExpressionKind::Local(local) => match self.view_origins.get(local) {
                Some(origins) if origins.len() == 1 => origins.iter().next().cloned(),
                Some(_) => None,
                None => Some(PlacePath::root(*local)),
            },
            FrontendExpressionKind::Field { .. } => self.place_of(id),
            FrontendExpressionKind::Index { .. } => self.place_of(id),
            FrontendExpressionKind::Try(inner) => self.borrow_origin(*inner),
            FrontendExpressionKind::Call {
                callee, arguments, ..
            } => {
                let target = match callee {
                    crate::verified_ir::FrontendCallable::Named(name) => name.clone(),
                    crate::verified_ir::FrontendCallable::Method { receiver, name } => {
                        let head =
                            self.expression(*receiver)
                                .and_then(|receiver| match &receiver.ty {
                                    Type::Vega { head, .. } => Some(head.clone()),
                                    _ => None,
                                })?;
                        format!("{head}.{name}")
                    }
                    crate::verified_ir::FrontendCallable::Value(_) => return None,
                };
                if let Some(target_function) = self
                    .functions
                    .iter()
                    .find(|function| function.name == target)
                {
                    let source = target_function.return_origin.as_deref()?;
                    if source == "self" {
                        if let crate::verified_ir::FrontendCallable::Method { receiver, .. } =
                            callee
                        {
                            return self
                                .place_of(*receiver)
                                .or_else(|| self.borrow_origin(*receiver));
                        }
                        return None;
                    }
                    let parameter_index = target_function.params.iter().position(|parameter| {
                        target_function
                            .locals
                            .get(parameter.local.0 as usize)
                            .is_some_and(|local| local.name == source)
                    })?;
                    let argument_index = target_function
                        .params
                        .iter()
                        .take(parameter_index)
                        .filter(|parameter| {
                            target_function
                                .locals
                                .get(parameter.local.0 as usize)
                                .is_some_and(|local| local.name != "self")
                        })
                        .count();
                    let argument = arguments.get(argument_index)?;
                    return self
                        .place_of(*argument)
                        .or_else(|| self.borrow_origin(*argument));
                }

                let contract = self
                    .borrow_contracts
                    .iter()
                    .find(|contract| contract.callee == target)?;
                let source = contract.return_origin.as_str();
                if source == "self" {
                    if let crate::verified_ir::FrontendCallable::Method { receiver, .. } = callee {
                        return self
                            .place_of(*receiver)
                            .or_else(|| self.borrow_origin(*receiver));
                    }
                    return None;
                }
                let parameter_index = contract
                    .params
                    .iter()
                    .position(|parameter| parameter == source)?;
                let argument_index = contract
                    .params
                    .iter()
                    .take(parameter_index)
                    .filter(|parameter| parameter.as_str() != "self")
                    .count();
                let argument = arguments.get(argument_index)?;
                self.place_of(*argument)
                    .or_else(|| self.borrow_origin(*argument))
            }
            _ => None,
        }
    }

    fn expression(&self, id: ValueId) -> Option<&FrontendExpression> {
        self.function
            .expressions
            .get(id.0 as usize)
            .filter(|expression| expression.id == id)
    }

    fn place_of(&self, id: ValueId) -> Option<PlacePath> {
        let expression = self.expression(id)?;
        match &expression.kind {
            FrontendExpressionKind::Local(local) => Some(PlacePath::root(*local)),
            FrontendExpressionKind::Field { base, name } => self
                .place_of(*base)
                .map(|place| place.project(Projection::Field(name.clone()))),
            FrontendExpressionKind::Index { base, .. } => self
                .place_of(*base)
                .map(|place| place.project(Projection::DynamicIndex)),
            _ => self.temporary_values.get(&id).copied().map(PlacePath::root),
        }
    }

    fn insert_last_use_end_borrows(&mut self) {
        let mut persistent_index = 0;
        while persistent_index < self.persistent_loans.len() {
            let persistent = self.persistent_loans[persistent_index].clone();
            persistent_index += 1;
            // EndBorrow insertados anteriormente pueden desplazar índices.
            // El inicio se vuelve a localizar por identidad estable del préstamo.
            let Some(start_index) =
                self.cfg
                    .blocks
                    .get(persistent.block as usize)
                    .and_then(|block| {
                        block.instructions.iter().position(|instruction| {
                            matches!(
                                instruction,
                                OwnershipInstruction::Event(
                                    OwnershipEvent::BorrowShared { loan, holder: Some(holder), .. }
                                    | OwnershipEvent::BorrowMut { loan, holder: Some(holder), .. }
                                ) if *loan == persistent.id && *holder == persistent.holder
                            )
                        })
                    })
            else {
                continue;
            };
            let live = compute_liveness(&self.cfg);
            let successors = cfg_successors(&self.cfg);
            let mut queue = VecDeque::from([(persistent.block, start_index + 1)]);
            let mut visited = BTreeSet::new();
            while let Some((block_id, first_event)) = queue.pop_front() {
                // La entrada 0 a un bloque por un backedge no equivale a la
                // visita inicial que comienza justo después de Borrow*.
                if !visited.insert((block_id, first_event)) {
                    continue;
                }
                let Some(instructions) = self
                    .cfg
                    .blocks
                    .get(block_id as usize)
                    .map(|block| block.instructions.clone())
                else {
                    continue;
                };
                if instructions.iter().skip(first_event).any(|instruction| {
                    matches!(
                        instruction,
                        OwnershipInstruction::Event(OwnershipEvent::EndBorrow { loan })
                            if *loan == persistent.id
                    )
                }) {
                    continue;
                }
                let has_conditional_end = instructions.iter().skip(first_event).any(|instruction| matches!(
                    instruction,
                    OwnershipInstruction::Event(OwnershipEvent::EndBorrowIfActive { loan }) if *loan == persistent.id
                ));
                let live_out = live.1.get(block_id as usize).cloned().unwrap_or_default();
                let mut live_after = live_out;
                let mut end_position = None;
                for index in (first_event..instructions.len()).rev() {
                    let Some(event) = instruction_event(&instructions[index]) else {
                        continue;
                    };
                    let (uses, defs) = event_use_def(event);
                    let is_new_borrow = matches!(
                        event,
                        OwnershipEvent::BorrowShared { holder: Some(holder), .. }
                            | OwnershipEvent::BorrowMut { holder: Some(holder), .. }
                            if *holder == persistent.holder
                    );
                    if defs.contains(&persistent.holder)
                        && !live_after.contains(&persistent.holder)
                        && !is_new_borrow
                    {
                        end_position = Some(index);
                        break;
                    }
                    if uses.contains(&persistent.holder) && !live_after.contains(&persistent.holder)
                    {
                        end_position = Some(index + 1);
                        break;
                    }
                    for def in defs {
                        live_after.remove(&def);
                    }
                    live_after.extend(uses);
                }

                if let Some(position) = end_position {
                    self.insert_end_borrow(block_id, position, persistent.id);
                    continue;
                }

                // Una liberación condicional de ámbito ya cierra este camino.
                // Aun así, el análisis busca primero el último uso anterior para
                // insertar un EndBorrow estricto tan pronto como deje de ser vivo.
                if has_conditional_end {
                    continue;
                }

                if block_id == persistent.block && !live_after.contains(&persistent.holder) {
                    self.insert_end_borrow(block_id, first_event, persistent.id);
                    continue;
                }

                if self.cfg.blocks.get(block_id as usize).is_some_and(|block| {
                    matches!(
                        &block.terminator,
                        OwnershipTerminator::Return(_)
                            | OwnershipTerminator::Propagate { .. }
                            | OwnershipTerminator::Unreachable
                    )
                }) {
                    self.insert_end_borrow(block_id, instructions.len(), persistent.id);
                    continue;
                }

                for successor in successors.get(block_id as usize).into_iter().flatten() {
                    let successor_live = live
                        .0
                        .get(*successor as usize)
                        .is_some_and(|set| set.contains(&persistent.holder));
                    if successor_live {
                        queue.push_back((*successor, 0));
                    } else {
                        self.split_edge_with_end_borrow(block_id, *successor, persistent.id);
                    }
                }
            }
        }
    }

    fn insert_end_borrow(&mut self, block: u32, position: usize, loan: LoanId) {
        // Un préstamo persistente puede existir solo en una rama o compartir
        // su obligación con IDs alias tras una unión. Su finalización por
        // liveness debe ser idempotente en esos caminos; EndBorrow estricto se
        // conserva para préstamos temporales y cierres explícitos.
        self.cfg.blocks[block as usize].instructions.insert(
            position,
            OwnershipInstruction::Event(OwnershipEvent::EndBorrowIfActive { loan }),
        );
    }

    fn prune_unreachable_blocks(&mut self) {
        let successors = cfg_successors(&self.cfg);
        let mut reachable = BTreeSet::new();
        let mut queue = VecDeque::from([self.cfg.entry]);
        while let Some(block) = queue.pop_front() {
            if !reachable.insert(block) {
                continue;
            }
            if let Some(next) = successors.get(block as usize) {
                queue.extend(next.iter().copied());
            }
        }

        let mut remap = vec![None; self.cfg.blocks.len()];
        let mut kept = Vec::with_capacity(reachable.len());
        for block in &self.cfg.blocks {
            if reachable.contains(&block.id) {
                remap[block.id as usize] = Some(kept.len() as u32);
                kept.push(block.clone());
            }
        }

        for block in &mut kept {
            block.id = remap[block.id as usize].expect("bloque conservado tiene nuevo ID");
            match &mut block.terminator {
                OwnershipTerminator::Jump(target) => {
                    *target = remap[*target as usize].expect("destino de bloque alcanzable");
                }
                OwnershipTerminator::Branch {
                    then_block,
                    else_block,
                    ..
                } => {
                    *then_block = remap[*then_block as usize].expect("rama alcanzable");
                    *else_block = remap[*else_block as usize].expect("rama alcanzable");
                }
                OwnershipTerminator::Match {
                    arms, otherwise, ..
                } => {
                    for (_, target) in arms {
                        *target = remap[*target as usize].expect("brazo alcanzable");
                    }
                    *otherwise = remap[*otherwise as usize].expect("fallback alcanzable");
                }
                OwnershipTerminator::ForNext { body, exit, .. } => {
                    *body = remap[*body as usize].expect("cuerpo alcanzable");
                    *exit = remap[*exit as usize].expect("salida alcanzable");
                }
                OwnershipTerminator::Try { success, error, .. } => {
                    *success = remap[*success as usize].expect("éxito alcanzable");
                    *error = remap[*error as usize].expect("error alcanzable");
                }
                OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable => {}
            }
        }
        self.cfg.entry = remap[self.cfg.entry as usize].expect("entry permanece alcanzable");
        self.cfg.blocks = kept;
    }

    fn split_edge_with_end_borrow(&mut self, from: u32, to: u32, loan: LoanId) {
        if let Some(existing) = self.edge_cleanup_blocks.get(&(from, to)).copied() {
            self.cfg.blocks[existing as usize]
                .instructions
                .push(OwnershipInstruction::Event(OwnershipEvent::EndBorrow {
                    loan,
                }));
            return;
        }
        let id = self.new_block();
        self.cfg.blocks[id as usize]
            .instructions
            .push(OwnershipInstruction::Event(OwnershipEvent::EndBorrow {
                loan,
            }));
        self.cfg.blocks[id as usize].terminator = OwnershipTerminator::Jump(to);
        redirect_edge(&mut self.cfg.blocks[from as usize].terminator, to, id);
        self.edge_cleanup_blocks.insert((from, to), id);
    }
}

fn instruction_event(instruction: &OwnershipInstruction) -> Option<&OwnershipEvent> {
    match instruction {
        OwnershipInstruction::Event(event) => Some(event),
        OwnershipInstruction::Operation(_) => None,
    }
}

fn collect_pattern_bindings(pattern: &FrontendPattern, output: &mut Vec<LocalId>) {
    match pattern {
        FrontendPattern::Bind(local) => output.push(*local),
        FrontendPattern::Variant { args, .. } => {
            for argument in args {
                collect_pattern_bindings(argument, output);
            }
        }
        FrontendPattern::Wildcard
        | FrontendPattern::Bool(_)
        | FrontendPattern::I64(_)
        | FrontendPattern::F64Bits(_)
        | FrontendPattern::String(_) => {}
    }
}

fn cfg_successors(cfg: &OwnershipCfg) -> Vec<Vec<u32>> {
    cfg.blocks
        .iter()
        .map(|block| match &block.terminator {
            OwnershipTerminator::Jump(target) => vec![*target],
            OwnershipTerminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![*then_block, *else_block],
            OwnershipTerminator::Match {
                arms, otherwise, ..
            } => {
                let mut targets: Vec<u32> = arms.iter().map(|(_, target)| *target).collect();
                targets.push(*otherwise);
                targets.sort_unstable();
                targets.dedup();
                targets
            }
            OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
            OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
            OwnershipTerminator::Return(_)
            | OwnershipTerminator::Propagate { .. }
            | OwnershipTerminator::Unreachable => Vec::new(),
        })
        .collect()
}

fn redirect_edge(terminator: &mut OwnershipTerminator, old: u32, new: u32) {
    match terminator {
        OwnershipTerminator::Jump(target) if *target == old => *target = new,
        OwnershipTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            if *then_block == old {
                *then_block = new;
            }
            if *else_block == old {
                *else_block = new;
            }
        }
        OwnershipTerminator::Match {
            arms, otherwise, ..
        } => {
            for (_, target) in arms {
                if *target == old {
                    *target = new;
                }
            }
            if *otherwise == old {
                *otherwise = new;
            }
        }
        OwnershipTerminator::ForNext { body, exit, .. } => {
            if *body == old {
                *body = new;
            }
            if *exit == old {
                *exit = new;
            }
        }
        OwnershipTerminator::Try { success, error, .. } => {
            if *success == old {
                *success = new;
            }
            if *error == old {
                *error = new;
            }
        }
        _ => {}
    }
}

fn event_use_def(event: &OwnershipEvent) -> (BTreeSet<LocalId>, BTreeSet<LocalId>) {
    let mut uses = BTreeSet::new();
    let mut defs = BTreeSet::new();
    match event {
        OwnershipEvent::Init { place } => {
            defs.insert(place.local);
        }
        OwnershipEvent::Read { place }
        | OwnershipEvent::Move { place }
        | OwnershipEvent::AssumeVariant { place, .. } => {
            uses.insert(place.local);
        }
        OwnershipEvent::Drop { place, .. } => {
            uses.insert(place.local);
        }
        OwnershipEvent::BorrowShared { origin, holder, .. }
        | OwnershipEvent::BorrowMut { origin, holder, .. } => {
            uses.insert(origin.local);
            if let Some(holder) = holder {
                defs.insert(*holder);
            }
        }
        OwnershipEvent::EndBorrow { .. } | OwnershipEvent::EndBorrowIfActive { .. } => {}
    }
    (uses, defs)
}

fn compute_liveness(cfg: &OwnershipCfg) -> (Vec<BTreeSet<LocalId>>, Vec<BTreeSet<LocalId>>) {
    let successors = cfg_successors(cfg);
    let mut live_in = vec![BTreeSet::new(); cfg.blocks.len()];
    let mut live_out = vec![BTreeSet::new(); cfg.blocks.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.iter().rev() {
            let id = block.id as usize;
            let mut out = BTreeSet::new();
            for successor in successors.get(id).into_iter().flatten() {
                if let Some(next) = live_in.get(*successor as usize) {
                    out.extend(next.iter().copied());
                }
            }
            let mut input = out.clone();
            for instruction in block.instructions.iter().rev() {
                let Some(event) = instruction_event(instruction) else {
                    continue;
                };
                let (uses, defs) = event_use_def(event);
                for def in defs {
                    input.remove(&def);
                }
                input.extend(uses);
            }
            if out != live_out[id] || input != live_in[id] {
                live_out[id] = out;
                live_in[id] = input;
                changed = true;
            }
        }
    }
    (live_in, live_out)
}

pub fn lower_function(
    function: &FrontendFunction,
    functions: &[FrontendFunction],
    borrow_contracts: &[FrontendBorrowContract],
) -> Result<OwnershipCfg, Vec<String>> {
    lower_function_with_conversions(function, functions, borrow_contracts, &[])
}

pub fn lower_function_with_conversions(
    function: &FrontendFunction,
    functions: &[FrontendFunction],
    borrow_contracts: &[FrontendBorrowContract],
    from_conversions: &[crate::verified_ir::FrontendFromConversion],
) -> Result<OwnershipCfg, Vec<String>> {
    Builder::new(function, functions, borrow_contracts, from_conversions).lower()
}

pub fn verify(function: &FrontendFunction, cfg: &OwnershipCfg) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if cfg.blocks.is_empty() || cfg.entry as usize >= cfg.blocks.len() {
        return Err(vec![
            "ownership CFG sin bloque de entrada válido".to_string()
        ]);
    }

    for (index, block) in cfg.blocks.iter().enumerate() {
        if block.id as usize != index {
            errors.push(format!("ownership CFG: bloque {} fuera de orden", block.id));
        }
        for target in terminator_targets(&block.terminator) {
            if target as usize >= cfg.blocks.len() {
                errors.push(format!(
                    "ownership CFG: el bloque {} salta al destino inexistente {}",
                    block.id, target
                ));
            }
        }
        for instruction in &block.instructions {
            let OwnershipInstruction::Operation(operation) = instruction else {
                continue;
            };
            let expression_exists = |value: ValueId| {
                function
                    .expressions
                    .get(value.0 as usize)
                    .is_some_and(|expression| expression.id == value)
            };
            let local_exists = |local: LocalId| {
                function
                    .locals
                    .get(local.0 as usize)
                    .is_some_and(|declaration| declaration.id == local)
            };
            match operation {
                OwnershipOperation::Declare { local, value }
                | OwnershipOperation::AssignLocal { local, value }
                    if !local_exists(*local) || !expression_exists(*value) =>
                {
                    errors.push(format!(
                        "ownership CFG: operación de binding inválida en bloque {}",
                        block.id
                    ));
                }
                OwnershipOperation::AssignPlace { target, value }
                    if !expression_exists(*target) || !expression_exists(*value) =>
                {
                    errors.push(format!(
                        "ownership CFG: operación de asignación de lugar inválida en bloque {}",
                        block.id
                    ));
                }
                OwnershipOperation::BindPattern { source, local }
                    if !local_exists(*local) || !local_exists(source.local) =>
                {
                    errors.push(format!(
                        "ownership CFG: binding de patrón inválido en bloque {}",
                        block.id
                    ));
                }
                OwnershipOperation::Invoke { call }
                    if !function
                        .expressions
                        .get(call.0 as usize)
                        .is_some_and(|expression| {
                            expression.id == *call
                                && matches!(&expression.kind, FrontendExpressionKind::Call { .. })
                        }) =>
                {
                    errors.push(format!("ownership CFG: Invoke referencia una llamada inexistente o inválida en bloque {}", block.id));
                }
                OwnershipOperation::Evaluate(value) if !expression_exists(*value) => {
                    errors.push(format!(
                        "ownership CFG: Evaluate referencia ValueId inexistente en bloque {}",
                        block.id
                    ));
                }
                _ => {}
            }
        }
        match &block.terminator {
            OwnershipTerminator::Branch { condition, .. } => {
                if function.expressions.get(condition.0 as usize).is_none_or(|expr| expr.ty != Type::Bool) {
                    errors.push(format!("ownership CFG: condición no Bool en bloque {}", block.id));
                }
            }
            OwnershipTerminator::Match { scrutinee, .. } => {
                if function.expressions.get(scrutinee.0 as usize).is_none() {
                    errors.push(format!("ownership CFG: scrutinee inexistente en bloque {}", block.id));
                }
            }
            OwnershipTerminator::ForNext { iterable, .. }
                if function.expressions.get(iterable.0 as usize).is_none() =>
            {
                errors.push(format!("ownership CFG: iterable inexistente en bloque {}", block.id));
            }
            OwnershipTerminator::ForNext { .. } => {}
            OwnershipTerminator::Try { operand, .. }
                if function.expressions.get(operand.0 as usize).is_none_or(|expression| {
                    !matches!(&expression.ty, Type::Vega { head, .. } if head == "Option" || head == "Result")
                }) =>
            {
                errors.push(format!(
                    "ownership CFG: ? requiere un operando Option o Result válido en bloque {}",
                    block.id
                ));
            }
            OwnershipTerminator::Try {
                operand, result, ..
            } if function.expressions.get(result.0 as usize).is_none_or(|expression| {
                expression.id != *result
                    || !matches!(expression.kind, FrontendExpressionKind::Try(value) if value == *operand)
            }) => {
                errors.push(format!(
                    "ownership CFG: Try no conserva el ValueId resultado correspondiente en bloque {}",
                    block.id
                ));
            }
            OwnershipTerminator::Propagate {
                operand, result, ..
            }
                if function.expressions.get(operand.0 as usize).is_none_or(|expression| {
                    !matches!(&expression.ty, Type::Vega { head, .. } if head == "Option" || head == "Result")
                }) || function.expressions.get(result.0 as usize).is_none_or(|expression| {
                    expression.id != *result
                        || !matches!(expression.kind, FrontendExpressionKind::Try(value) if value == *operand)
                }) =>
            {
                errors.push(format!(
                    "ownership CFG: propagación de un valor que no es Option/Result en bloque {}",
                    block.id
                ));
            }
            _ => {}
        }
    }
    for block in &cfg.blocks {
        if let OwnershipTerminator::Propagate {
            operand,
            result,
            error_conversion,
        } = &block.terminator
        {
            let has_matching_try = cfg.blocks.iter().any(|candidate| {
                matches!(
                    &candidate.terminator,
                    OwnershipTerminator::Try {
                        operand: try_operand,
                        result: try_result,
                        error_conversion: try_conversion,
                        error,
                        ..
                    } if try_operand == operand
                        && try_result == result
                        && try_conversion == error_conversion
                        && *error == block.id
                )
            });
            if !has_matching_try {
                errors.push(format!(
                    "ownership CFG: Propagate de ValueId {} no corresponde a la rama error de un Try en bloque {}",
                    result.0, block.id
                ));
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let successors = cfg_successors(cfg);
    let mut reachable = BTreeSet::new();
    let mut reach_queue = VecDeque::from([cfg.entry]);
    while let Some(block) = reach_queue.pop_front() {
        if !reachable.insert(block) {
            continue;
        }
        if let Some(next) = successors.get(block as usize) {
            reach_queue.extend(next.iter().copied());
        }
    }
    if reachable.len() != cfg.blocks.len() {
        for block in 0..cfg.blocks.len() {
            if !reachable.contains(&(block as u32)) {
                errors.push(format!("ownership CFG: bloque inalcanzable {block}"));
            }
        }
        return Err(errors);
    }

    let mut incoming: Vec<Option<FlowState>> = vec![None; cfg.blocks.len()];
    let mut initial = FlowState::default();
    for parameter in &function.params {
        initial
            .places
            .insert(PlacePath::root(parameter.local), PlaceState::Initialized);
    }
    incoming[cfg.entry as usize] = Some(initial);
    let mut queue = VecDeque::from([cfg.entry]);
    let mut queued = BTreeSet::from([cfg.entry]);
    let mut iterations = 0usize;

    while let Some(block_id) = queue.pop_front() {
        queued.remove(&block_id);
        iterations += 1;
        if iterations > cfg.blocks.len().saturating_mul(4096).max(4096) {
            errors.push("ownership CFG: el análisis no converge al punto fijo".to_string());
            break;
        }
        let Some(mut state) = incoming[block_id as usize].clone() else {
            continue;
        };
        let block = &cfg.blocks[block_id as usize];
        for (index, instruction) in block.instructions.iter().enumerate() {
            if let OwnershipInstruction::Event(event) = instruction {
                transfer_event(function, block_id, index, event, &mut state, &mut errors);
            }
        }

        if matches!(
            &block.terminator,
            OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable
        ) {
            for (loan, active) in &state.loans {
                errors.push(format!(
                    "ownership CFG: préstamo {} de LocalId {} sigue activo al salir del bloque {}",
                    loan.0,
                    active
                        .origins
                        .iter()
                        .next()
                        .map_or(0, |origin| origin.local.0),
                    block_id
                ));
            }
            for local in &function.locals {
                if !local.ty.is_resource() {
                    continue;
                }
                if function.params.iter().any(|parameter| {
                    parameter.local == local.id && parameter.mode != ParamMode::Own
                }) {
                    continue;
                }
                let place = PlacePath::root(local.id);
                let place_state = state.state_of(&place);
                if matches!(place_state, PlaceState::Initialized | PlaceState::Maybe) {
                    errors.push(format!(
                        "ownership CFG: '{}' sale del bloque {} sin Drop ni transferencia",
                        local.name, block_id
                    ));
                }
            }
        }

        for successor in successors.get(block_id as usize).into_iter().flatten() {
            let slot = &mut incoming[*successor as usize];
            let next = match slot {
                None => state.clone(),
                Some(previous) => {
                    let joined = previous.join(&state);
                    if joined.incompatible_loans && !previous.incompatible_loans {
                        errors.push(format!(
                            "ownership CFG: préstamos incompatibles al unir caminos en bloque {}",
                            successor
                        ));
                    }
                    joined
                }
            };
            if slot.as_ref() != Some(&next) {
                *slot = Some(next);
                if queued.insert(*successor) {
                    queue.push_back(*successor);
                }
            }
        }
    }

    errors.sort();
    errors.dedup();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn terminator_targets(terminator: &OwnershipTerminator) -> Vec<u32> {
    match terminator {
        OwnershipTerminator::Jump(target) => vec![*target],
        OwnershipTerminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![*then_block, *else_block],
        OwnershipTerminator::Match {
            arms, otherwise, ..
        } => {
            let mut targets: Vec<u32> = arms.iter().map(|(_, target)| *target).collect();
            targets.push(*otherwise);
            targets
        }
        OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
        OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
        OwnershipTerminator::Return(_)
        | OwnershipTerminator::Propagate { .. }
        | OwnershipTerminator::Unreachable => Vec::new(),
    }
}

fn is_prefix(left: &PlacePath, right: &PlacePath) -> bool {
    left.local == right.local
        && left.projections.len() <= right.projections.len()
        && left
            .projections
            .iter()
            .zip(&right.projections)
            .all(|(a, b)| a == b)
}

fn places_overlap(left: &PlacePath, right: &PlacePath) -> bool {
    if left.local != right.local {
        return false;
    }
    for (a, b) in left.projections.iter().zip(&right.projections) {
        if a == b {
            continue;
        }
        return match (a, b) {
            (Projection::DynamicIndex, _) | (_, Projection::DynamicIndex) => true,
            (
                Projection::VariantField {
                    variant: left_variant,
                    index: left_index,
                },
                Projection::VariantField {
                    variant: right_variant,
                    index: right_index,
                },
            ) => left_variant == right_variant && left_index == right_index,
            (Projection::Field(_), Projection::Field(_)) => false,
            _ => true,
        };
    }
    true
}

fn ensure_place_available(
    state: &FlowState,
    place: &PlacePath,
    function: &FrontendFunction,
    block: u32,
    index: usize,
    errors: &mut Vec<String>,
) -> bool {
    let status = state.state_of(place);
    let root = state.root_state(place.local);
    let partial_move = state.places.iter().any(|(other, status)| {
        other.local == place.local
            && !other.projections.is_empty()
            && (is_prefix(place, other) || is_prefix(other, place))
            && matches!(
                status,
                PlaceState::Moved | PlaceState::Dropped | PlaceState::Maybe
            )
    });
    let variant_ok = place
        .projections
        .iter()
        .enumerate()
        .filter_map(|(index, projection)| match projection {
            Projection::VariantField { variant, .. } => {
                let parent = PlacePath {
                    local: place.local,
                    projections: place.projections[..index].to_vec(),
                };
                Some((parent, variant))
            }
            _ => None,
        })
        .all(|(parent, variant)| {
            state
                .variants
                .get(&parent)
                .is_some_and(|actual| actual == variant)
        });
    if !matches!(status, PlaceState::Initialized)
        || matches!(
            root,
            PlaceState::Moved | PlaceState::Dropped | PlaceState::Uninitialized | PlaceState::Maybe
        )
        || partial_move && place.projections.is_empty()
        || !variant_ok
    {
        let name = function
            .locals
            .get(place.local.0 as usize)
            .map_or("?", |local| local.name.as_str());
        errors.push(format!(
            "ownership CFG: lectura/movimiento inválido de '{}'{:?} en bloque {} instrucción {}",
            name, place.projections, block, index
        ));
        return false;
    }
    true
}

fn transfer_event(
    function: &FrontendFunction,
    block: u32,
    index: usize,
    event: &OwnershipEvent,
    state: &mut FlowState,
    errors: &mut Vec<String>,
) {
    let local_exists = |place: &PlacePath| function.locals.get(place.local.0 as usize).is_some();
    match event {
        OwnershipEvent::Init { place } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: Init referencia LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if !place.projections.is_empty() {
                let root = state.root_state(place.local);
                if root != PlaceState::Initialized {
                    errors.push(format!("ownership CFG: reinicialización de campo con agregado no inicializado o posiblemente movido en bloque {block}"));
                    return;
                }
                state.places.retain(|candidate, _| {
                    candidate.local != place.local
                        || !is_prefix(place, candidate)
                        || candidate == place
                });
            } else {
                if function
                    .locals
                    .get(place.local.0 as usize)
                    .is_some_and(|local| local.ty.is_resource())
                    && matches!(
                        state.state_of(place),
                        PlaceState::Initialized | PlaceState::Maybe
                    )
                {
                    errors.push(format!(
                        "ownership CFG: Init sobrescribe el recurso '{}' sin Drop o transferencia previa en bloque {block}",
                        function.locals[place.local.0 as usize].name
                    ));
                    return;
                }
                state.variants.remove(place);
                state.places.retain(|candidate, _| {
                    candidate.local != place.local || candidate.projections.is_empty()
                });
            }
            state.places.insert(place.clone(), PlaceState::Initialized);
        }
        OwnershipEvent::Read { place } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: Read referencia LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if !ensure_place_available(state, place, function, block, index, errors) {
                return;
            }
            if state.loans.values().any(|loan| {
                loan.kind == LoanKind::Mutable
                    && loan
                        .origins
                        .iter()
                        .any(|origin| places_overlap(origin, place))
            }) {
                errors.push(format!(
                    "ownership CFG: lectura incompatible con préstamo mutable en bloque {block}"
                ));
            }
        }
        OwnershipEvent::Move { place } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: Move referencia LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if function.params.iter().any(|parameter| {
                parameter.local == place.local
                    && matches!(parameter.mode, ParamMode::Read | ParamMode::Mut)
            }) {
                errors.push(format!(
                    "ownership CFG: no se puede mover '{}' a través de un parámetro prestado",
                    function.locals[place.local.0 as usize].name
                ));
                return;
            }
            if function
                .locals
                .get(place.local.0 as usize)
                .is_some_and(|local| local.ty.is_reference())
            {
                errors.push(format!(
                    "ownership CFG: no se puede mover una vista o referencia en bloque {block}"
                ));
                return;
            }
            if place.projections.is_empty()
                && function
                    .locals
                    .get(place.local.0 as usize)
                    .is_some_and(|local| local.ty.is_copy())
            {
                errors.push(format!(
                    "ownership CFG: Move aplicado a un local Copy en bloque {block}"
                ));
                return;
            }
            if !ensure_place_available(state, place, function, block, index, errors) {
                return;
            }
            if state.loans.values().any(|loan| {
                loan.origins
                    .iter()
                    .any(|origin| places_overlap(origin, place))
            }) {
                errors.push(format!("ownership CFG: movimiento mientras existe un préstamo solapado en bloque {block}"));
            }
            state.places.insert(place.clone(), PlaceState::Moved);
            state.places.retain(|candidate, _| {
                candidate.local != place.local || !is_prefix(place, candidate) || candidate == place
            });
            if place.projections.is_empty() {
                state.variants.remove(place);
            }
        }
        OwnershipEvent::BorrowShared {
            loan,
            origin,
            holder,
        } => {
            start_loan(
                LoanRequest {
                    id: *loan,
                    origin,
                    holder: *holder,
                    kind: LoanKind::Shared,
                },
                function,
                block,
                index,
                state,
                errors,
            );
        }
        OwnershipEvent::BorrowMut {
            loan,
            origin,
            holder,
        } => {
            start_loan(
                LoanRequest {
                    id: *loan,
                    origin,
                    holder: *holder,
                    kind: LoanKind::Mutable,
                },
                function,
                block,
                index,
                state,
                errors,
            );
        }
        OwnershipEvent::EndBorrow { loan } => {
            if state.remove_loan(*loan).is_none() {
                errors.push(format!("ownership CFG: EndBorrow del préstamo {} inexistente o ya finalizado en bloque {block}", loan.0));
            }
        }
        OwnershipEvent::EndBorrowIfActive { loan } => {
            state.remove_loan(*loan);
        }
        OwnershipEvent::Drop { place, ty } => {
            let Some(local) = function.locals.get(place.local.0 as usize) else {
                errors.push(format!(
                    "ownership CFG: Drop referencia LocalId inexistente en bloque {block}"
                ));
                return;
            };
            if !ty.is_resource() {
                errors.push(format!(
                    "ownership CFG: Drop sin tipo propietario en bloque {block}"
                ));
                return;
            }
            if place.projections.is_empty() && local.ty != *ty {
                errors.push(format!(
                    "ownership CFG: tipo de Drop no coincide con el local '{}' en bloque {block}",
                    local.name
                ));
                return;
            }
            if state.loans.values().any(|loan| {
                loan.origins
                    .iter()
                    .any(|origin| places_overlap(origin, place))
            }) {
                errors.push(format!(
                    "ownership CFG: Drop mientras existe un préstamo solapado en bloque {block}"
                ));
            }
            let current = state.state_of(place);
            if current == PlaceState::Dropped {
                errors.push(format!(
                    "ownership CFG: doble Drop del mismo lugar en bloque {block}"
                ));
                return;
            }
            if matches!(current, PlaceState::Initialized | PlaceState::Maybe) {
                state.places.retain(|candidate, _| {
                    candidate.local != place.local
                        || !is_prefix(place, candidate)
                        || candidate == place
                });
                state.places.insert(place.clone(), PlaceState::Dropped);
                if place.projections.is_empty() {
                    state.variants.remove(place);
                }
            }
        }
        OwnershipEvent::AssumeVariant { place, variant } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: variante sobre LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if ensure_place_available(state, place, function, block, index, errors) {
                state.variants.insert(place.clone(), variant.clone());
            }
        }
    }
}

fn start_loan(
    request: LoanRequest<'_>,
    function: &FrontendFunction,
    block: u32,
    index: usize,
    state: &mut FlowState,
    errors: &mut Vec<String>,
) {
    if state.contains_loan(request.id) {
        errors.push(format!(
            "ownership CFG: LoanId {} reutilizado en bloque {block}",
            request.id.0
        ));
        return;
    }
    if !ensure_place_available(state, request.origin, function, block, index, errors) {
        return;
    }
    let conflict = state.loans.values().any(|active| {
        active
            .origins
            .iter()
            .any(|active_origin| places_overlap(active_origin, request.origin))
            && (request.kind == LoanKind::Mutable || active.kind == LoanKind::Mutable)
    });
    if conflict {
        errors.push(format!("ownership CFG: préstamo {:?} incompatible con otro préstamo solapado en bloque {block}", request.kind));
        return;
    }
    state.loans.insert(
        request.id,
        ActiveLoan {
            origins: BTreeSet::from([request.origin.clone()]),
            kind: request.kind,
            holder: request.holder,
            ids: BTreeSet::from([request.id]),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projections_of_different_struct_fields_do_not_overlap() {
        let root = PlacePath::root(LocalId(0));
        let a = root.project(Projection::Field("a".into()));
        let b = root.project(Projection::Field("b".into()));
        assert!(!places_overlap(&a, &b));
        assert!(places_overlap(&root, &a));
    }

    #[test]
    fn dynamic_indexes_are_conservatively_overlapping() {
        let root = PlacePath::root(LocalId(0));
        let a = root.project(Projection::DynamicIndex);
        let b = root.project(Projection::DynamicIndex);
        assert!(places_overlap(&a, &b));
    }

    #[test]
    fn flow_join_marks_partial_initialization_as_maybe() {
        assert_eq!(
            join_place_state(PlaceState::Initialized, PlaceState::Moved),
            PlaceState::Maybe
        );
        assert_eq!(
            join_place_state(PlaceState::Moved, PlaceState::Moved),
            PlaceState::Moved
        );
    }

    #[test]
    fn flow_join_preserves_all_origins_for_a_persistent_holder_loan() {
        let mut left = FlowState::default();
        let mut right = FlowState::default();
        let id = LoanId(7);
        left.loans.insert(
            id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
                kind: LoanKind::Shared,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([id]),
            },
        );
        right.loans.insert(
            id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
                kind: LoanKind::Shared,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([id]),
            },
        );

        let joined = left.join(&right);
        let loan = joined.loans.get(&id).expect("loan survives join");
        assert_eq!(loan.origins.len(), 2);
        assert_eq!(loan.ids, BTreeSet::from([id]));
        assert!(!joined.incompatible_loans);
    }

    #[test]
    fn flow_join_merges_distinct_branch_loan_ids_for_the_same_persistent_holder() {
        let mut left = FlowState::default();
        let mut right = FlowState::default();
        let left_id = LoanId(2);
        let right_id = LoanId(9);
        left.loans.insert(
            left_id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
                kind: LoanKind::Shared,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([left_id]),
            },
        );
        right.loans.insert(
            right_id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
                kind: LoanKind::Shared,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([right_id]),
            },
        );

        let mut joined = left.join(&right);
        assert!(!joined.incompatible_loans);
        assert_eq!(joined.loans.len(), 1);
        let active = joined.loans.values().next().expect("merged loan");
        assert_eq!(
            active.origins,
            BTreeSet::from([PlacePath::root(LocalId(0)), PlacePath::root(LocalId(1)),])
        );
        assert_eq!(active.ids, BTreeSet::from([left_id, right_id]));
        assert!(joined.remove_loan(right_id).is_some());
        assert!(
            joined.loans.is_empty(),
            "cualquiera de los IDs de rama finaliza la vista fusionada"
        );
    }

    #[test]
    fn flow_join_rejects_branch_loans_with_different_modes_or_missing_paths() {
        let mut left = FlowState::default();
        let mut right = FlowState::default();
        let left_id = LoanId(3);
        let right_id = LoanId(4);
        left.loans.insert(
            left_id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
                kind: LoanKind::Shared,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([left_id]),
            },
        );
        right.loans.insert(
            right_id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
                kind: LoanKind::Mutable,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([right_id]),
            },
        );
        assert!(left.join(&right).incompatible_loans);

        let mut missing_path = FlowState::default();
        missing_path.loans.insert(
            left_id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
                kind: LoanKind::Shared,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([left_id]),
            },
        );
        assert!(missing_path.join(&FlowState::default()).incompatible_loans);
    }

    #[test]
    fn branch_edge_can_be_split_to_end_a_loan() {
        let mut terminator = OwnershipTerminator::Branch {
            condition: ValueId(0),
            then_block: 1,
            else_block: 2,
        };
        redirect_edge(&mut terminator, 2, 3);
        assert_eq!(
            terminator,
            OwnershipTerminator::Branch {
                condition: ValueId(0),
                then_block: 1,
                else_block: 3,
            }
        );
    }

    fn cfg_fixture() -> FrontendFunction {
        let list_ty = Type::Vega {
            head: "List".to_string(),
            args: vec![Type::I64],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        };
        FrontendFunction {
            name: "cfg_fixture".to_string(),
            params: vec![
                crate::verified_ir::FrontendParameter {
                    local: LocalId(0),
                    mode: ParamMode::Read,
                },
                crate::verified_ir::FrontendParameter {
                    local: LocalId(1),
                    mode: ParamMode::Own,
                },
            ],
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![
                crate::verified_ir::FrontendLocal {
                    id: LocalId(0),
                    name: "condition".to_string(),
                    ty: Type::Bool,
                    mutable: false,
                    parameter: Some(ParamMode::Read),
                },
                crate::verified_ir::FrontendLocal {
                    id: LocalId(1),
                    name: "items".to_string(),
                    ty: list_ty,
                    mutable: true,
                    parameter: Some(ParamMode::Own),
                },
                crate::verified_ir::FrontendLocal {
                    id: LocalId(2),
                    name: "item".to_string(),
                    ty: Type::I64,
                    mutable: false,
                    parameter: None,
                },
            ],
            expressions: vec![
                FrontendExpression {
                    id: ValueId(0),
                    ty: Type::Bool,
                    access: crate::verified_ir::FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(0)),
                },
                FrontendExpression {
                    id: ValueId(1),
                    ty: Type::Vega {
                        head: "List".to_string(),
                        args: vec![Type::I64],
                        ownership: crate::verified_ir::ValueOwnership::Owned,
                    },
                    access: crate::verified_ir::FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(1)),
                },
            ],
            temporary_values: Vec::new(),
            body: vec![
                FrontendStatement {
                    kind: FrontendStatementKind::If {
                        branches: vec![(
                            ValueId(0),
                            vec![FrontendStatement {
                                kind: FrontendStatementKind::Evaluate(ValueId(0)),
                            }],
                        )],
                        else_body: Some(Vec::new()),
                    },
                },
                FrontendStatement {
                    kind: FrontendStatementKind::While {
                        condition: ValueId(0),
                        body: vec![FrontendStatement {
                            kind: FrontendStatementKind::Break,
                        }],
                    },
                },
                FrontendStatement {
                    kind: FrontendStatementKind::For {
                        pattern: FrontendPattern::Bind(LocalId(2)),
                        mutable: false,
                        iterable: ValueId(1),
                        body: vec![FrontendStatement {
                            kind: FrontendStatementKind::Continue,
                        }],
                    },
                },
                FrontendStatement {
                    kind: FrontendStatementKind::Match {
                        scrutinee: ValueId(0),
                        arms: vec![
                            (FrontendPattern::Bool(true), Vec::new()),
                            (FrontendPattern::Bool(false), Vec::new()),
                        ],
                    },
                },
                FrontendStatement {
                    kind: FrontendStatementKind::Return(None),
                },
            ],
            ownership_cfg: OwnershipCfg::default(),
            ownership_checked: true,
        }
    }

    fn branch_drop_cfg(function: &FrontendFunction, join_drop_count: usize) -> OwnershipCfg {
        let place = PlacePath::root(LocalId(1));
        let ty = function.locals[1].ty.clone();
        let join_instructions: Vec<OwnershipInstruction> = (0..join_drop_count)
            .map(|_| {
                OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: place.clone(),
                    ty: ty.clone(),
                })
            })
            .collect();

        OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 1,
                        else_block: 2,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: place.clone(),
                        ty: ty.clone(),
                    })],
                    terminator: OwnershipTerminator::Jump(3),
                },
                OwnershipBlock {
                    id: 2,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(3),
                },
                OwnershipBlock {
                    id: 3,
                    instructions: join_instructions,
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        }
    }

    #[test]
    fn ownership_block_preserves_event_operation_interleaving() {
        let function = cfg_fixture();
        let mut builder = Builder::new(&function, &[], &[], &[]);
        let entry = builder.new_block();
        builder.current = Some(entry);

        let read = OwnershipEvent::Read {
            place: PlacePath::root(LocalId(0)),
        };
        let evaluate = OwnershipOperation::Evaluate(ValueId(0));
        let end = OwnershipEvent::EndBorrow { loan: LoanId(77) };
        builder.emit(read.clone());
        builder.emit_operation(evaluate.clone());
        builder.emit(end.clone());

        assert_eq!(
            builder.cfg.blocks[entry as usize].instructions,
            vec![
                OwnershipInstruction::Event(read),
                OwnershipInstruction::Operation(evaluate),
                OwnershipInstruction::Event(end),
            ],
        );
        assert_eq!(builder.cfg.blocks[entry as usize].events().count(), 2);
        assert_eq!(builder.cfg.blocks[entry as usize].operations().count(), 1);
    }

    #[test]
    fn verifier_rejects_a_resource_not_dropped_on_every_branch() {
        let function = cfg_fixture();
        let cfg = branch_drop_cfg(&function, 0);
        let errors = verify(&function, &cfg).expect_err("la rama sin Drop debe ser rechazada");
        assert!(
            errors
                .iter()
                .any(|error| error.contains("sale del bloque 3 sin Drop")),
            "{errors:#?}"
        );
    }

    #[test]
    fn conditional_join_drop_cleans_only_the_path_still_initialized() {
        let function = cfg_fixture();
        let cfg = branch_drop_cfg(&function, 1);
        verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn verifier_rejects_a_second_drop_after_join_cleanup() {
        let function = cfg_fixture();
        let cfg = branch_drop_cfg(&function, 2);
        let errors = verify(&function, &cfg).expect_err("un segundo Drop debe ser rechazado");
        assert!(
            errors.iter().any(|error| error.contains("doble Drop")),
            "{errors:#?}"
        );
    }

    #[test]
    fn lowers_if_match_while_for_break_continue_and_return_to_real_cfg() {
        let function = cfg_fixture();
        let cfg = lower_function(&function, &[], &[]).expect("CFG lowering");
        assert!(cfg
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, OwnershipTerminator::Branch { .. })));
        assert!(cfg
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, OwnershipTerminator::Match { .. })));
        assert!(cfg
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, OwnershipTerminator::ForNext { .. })));
        assert!(cfg
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, OwnershipTerminator::Return(_))));
        assert!(
            cfg.blocks
                .iter()
                .filter(|block| matches!(&block.terminator, OwnershipTerminator::Jump(_)))
                .count()
                >= 2
        );
        verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn verifier_rejects_move_from_read_or_mut_parameter() {
        let function = cfg_fixture();
        let mut state = FlowState::default();
        state
            .places
            .insert(PlacePath::root(LocalId(0)), PlaceState::Initialized);
        let mut errors = Vec::new();
        transfer_event(
            &function,
            0,
            0,
            &OwnershipEvent::Move {
                place: PlacePath::root(LocalId(0)),
            },
            &mut state,
            &mut errors,
        );
        assert!(
            errors
                .iter()
                .any(|error| error.contains("parámetro prestado")),
            "{errors:#?}"
        );
    }

    #[test]
    fn persistent_loan_ends_after_its_holder_last_use() {
        let string_ty = Type::String;
        let view_ty = Type::Ref {
            kind: crate::verified_ir::BorrowKind::Shared,
            pointee: Box::new(Type::String),
        };
        let borrow_contract = FrontendBorrowContract {
            callee: "rust_math::borrow_text".to_string(),
            params: vec!["source".to_string()],
            return_origin: "source".to_string(),
        };
        let caller = FrontendFunction {
            name: "caller".to_string(),
            params: vec![crate::verified_ir::FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![
                crate::verified_ir::FrontendLocal {
                    id: LocalId(0),
                    name: "owned".to_string(),
                    ty: string_ty.clone(),
                    mutable: true,
                    parameter: Some(ParamMode::Own),
                },
                crate::verified_ir::FrontendLocal {
                    id: LocalId(1),
                    name: "view".to_string(),
                    ty: view_ty.clone(),
                    mutable: false,
                    parameter: None,
                },
            ],
            expressions: vec![
                FrontendExpression {
                    id: ValueId(0),
                    ty: string_ty.clone(),
                    access: crate::verified_ir::FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(0)),
                },
                FrontendExpression {
                    id: ValueId(1),
                    ty: view_ty.clone(),
                    access: crate::verified_ir::FrontendAccess::Read,
                    kind: FrontendExpressionKind::Call {
                        callee: crate::verified_ir::FrontendCallable::Named(
                            "rust_math::borrow_text".to_string(),
                        ),
                        arguments: vec![ValueId(0)],
                        argument_modes: vec![ParamMode::Read],
                        expected_argument_types: vec![string_ty],
                        receiver_mode: None,
                    },
                },
                FrontendExpression {
                    id: ValueId(2),
                    ty: view_ty.clone(),
                    access: crate::verified_ir::FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(1)),
                },
                FrontendExpression {
                    id: ValueId(3),
                    ty: view_ty,
                    access: crate::verified_ir::FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(1)),
                },
            ],
            temporary_values: Vec::new(),
            body: vec![
                FrontendStatement {
                    kind: FrontendStatementKind::Declare {
                        local: LocalId(1),
                        value: ValueId(1),
                    },
                },
                FrontendStatement {
                    kind: FrontendStatementKind::Evaluate(ValueId(2)),
                },
                FrontendStatement {
                    kind: FrontendStatementKind::Evaluate(ValueId(3)),
                },
                FrontendStatement {
                    kind: FrontendStatementKind::Return(None),
                },
            ],
            ownership_cfg: OwnershipCfg::default(),
            ownership_checked: true,
        };

        let cfg = lower_function(&caller, &[], std::slice::from_ref(&borrow_contract))
            .expect("CFG lowering for persistent borrow");
        let events: Vec<&OwnershipEvent> =
            cfg.blocks.iter().flat_map(|block| block.events()).collect();
        let borrow_index = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    OwnershipEvent::BorrowShared { origin, holder: Some(LocalId(1)), .. }
                        if origin == &PlacePath::root(LocalId(0))
                )
            })
            .expect("persistent borrow event");
        let read_indices: Vec<usize> = events.iter().enumerate().filter_map(|(index, event)| {
            matches!(event, OwnershipEvent::Read { place } if *place == PlacePath::root(LocalId(1)))
                .then_some(index)
        }).collect();
        let persistent_id = match events[borrow_index] {
            OwnershipEvent::BorrowShared { loan, .. } => *loan,
            _ => unreachable!("borrow_index always points at BorrowShared"),
        };
        let end_index = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    OwnershipEvent::EndBorrowIfActive { loan } if *loan == persistent_id
                )
            })
            .expect("finalización idempotente del préstamo persistente");
        assert_eq!(read_indices.len(), 2);
        assert!(borrow_index < read_indices[0]);
        assert!(
            read_indices[1] < end_index,
            "el préstamo debe terminar después del último uso"
        );
        verify(&caller, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));

        // Un contrato from también debe conservar la exclusividad de una vista
        // mutable, en lugar de convertirla silenciosamente en compartida.
        let mut mutable_caller = caller.clone();
        let mutable_view_ty = Type::Ref {
            kind: crate::verified_ir::BorrowKind::Mutable,
            pointee: Box::new(Type::String),
        };
        mutable_caller.locals[1].ty = mutable_view_ty.clone();
        mutable_caller.expressions[1].ty = mutable_view_ty.clone();
        mutable_caller.expressions[2].ty = mutable_view_ty.clone();
        mutable_caller.expressions[3].ty = mutable_view_ty;
        let mutable_cfg =
            lower_function(&mutable_caller, &[], std::slice::from_ref(&borrow_contract))
                .expect("CFG lowering for persistent mutable borrow");
        assert!(
            mutable_cfg
                .blocks
                .iter()
                .any(|block| block.events().any(|event| {
                    matches!(
                        event,
                        OwnershipEvent::BorrowMut {
                            holder: Some(LocalId(1)),
                            ..
                        }
                    )
                })),
            "la vista mutable debe crear BorrowMut"
        );
        verify(&mutable_caller, &mutable_cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn propagation_inside_nested_for_loops_ends_iterators_before_dropping_sources() {
        let mut function = cfg_fixture();
        let option_ty = Type::Vega {
            head: "Option".to_string(),
            args: vec![Type::I64],
            ownership: crate::verified_ir::ValueOwnership::Copy,
        };
        function.locals.push(crate::verified_ir::FrontendLocal {
            id: LocalId(3),
            name: "maybe".to_string(),
            ty: option_ty.clone(),
            mutable: false,
            parameter: Some(ParamMode::Read),
        });
        function.params.push(crate::verified_ir::FrontendParameter {
            local: LocalId(3),
            mode: ParamMode::Read,
        });
        function.expressions.push(FrontendExpression {
            id: ValueId(2),
            ty: option_ty,
            access: crate::verified_ir::FrontendAccess::Read,
            kind: FrontendExpressionKind::Local(LocalId(3)),
        });
        function.expressions.push(FrontendExpression {
            id: ValueId(3),
            ty: Type::I64,
            access: crate::verified_ir::FrontendAccess::Read,
            kind: FrontendExpressionKind::Try(ValueId(2)),
        });
        function.body = vec![
            FrontendStatement {
                kind: FrontendStatementKind::For {
                    pattern: FrontendPattern::Wildcard,
                    mutable: false,
                    iterable: ValueId(1),
                    body: vec![FrontendStatement {
                        kind: FrontendStatementKind::For {
                            pattern: FrontendPattern::Wildcard,
                            mutable: false,
                            iterable: ValueId(1),
                            body: vec![FrontendStatement {
                                kind: FrontendStatementKind::Evaluate(ValueId(3)),
                            }],
                        },
                    }],
                },
            },
            FrontendStatement {
                kind: FrontendStatementKind::Return(None),
            },
        ];

        let cfg = lower_function(&function, &[], &[]).expect("lowering nested for with ?");
        let iterator_loans: Vec<LoanId> = cfg.blocks.iter()
            .flat_map(|block| block.events().enumerate().map(move |(index, event)| (block, index, event)))
            .filter_map(|(block, index, event)| match event {
                OwnershipEvent::BorrowShared { loan, origin, holder: None }
                    if *origin == PlacePath::root(LocalId(1))
                        && !block.events().skip(index + 1).any(|later| {
                            matches!(later, OwnershipEvent::EndBorrow { loan: ended } if ended == loan)
                        }) => Some(*loan),
                _ => None,
            })
            .collect();
        assert_eq!(
            iterator_loans.len(),
            2,
            "deben existir ambos préstamos de iterador"
        );
        let outer_loan = iterator_loans[0];
        let inner_loan = iterator_loans[1];

        let propagation = cfg
            .blocks
            .iter()
            .find(|block| matches!(block.terminator, OwnershipTerminator::Propagate { .. }))
            .expect("camino de propagación");
        let inner_end = propagation
            .events()
            .position(
                |event| matches!(event, OwnershipEvent::EndBorrow { loan } if *loan == inner_loan),
            )
            .expect("fin del préstamo del bucle interior");
        let outer_end = propagation
            .events()
            .position(
                |event| matches!(event, OwnershipEvent::EndBorrow { loan } if *loan == outer_loan),
            )
            .expect("fin del préstamo del bucle exterior");
        let drop = propagation.events().position(|event| {
            matches!(event, OwnershipEvent::Drop { place, .. } if *place == PlacePath::root(LocalId(1)))
        }).expect("destrucción del iterable");
        assert!(
            inner_end < outer_end,
            "los préstamos se cierran de dentro hacia fuera"
        );
        assert!(
            outer_end < drop,
            "todos los préstamos deben finalizar antes de Drop"
        );
        verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn init_cannot_overwrite_a_live_owned_local_without_drop() {
        let function = cfg_fixture();
        let place = PlacePath::root(LocalId(1));
        let mut state = FlowState::default();
        state.places.insert(place.clone(), PlaceState::Initialized);
        let mut errors = Vec::new();

        transfer_event(
            &function,
            0,
            0,
            &OwnershipEvent::Init {
                place: place.clone(),
            },
            &mut state,
            &mut errors,
        );

        assert!(
            errors
                .iter()
                .any(|error| error.contains("sobrescribe el recurso")),
            "una inicialización nueva no debe perder un recurso vivo: {errors:#?}"
        );
        assert_eq!(state.state_of(&place), PlaceState::Initialized);
    }

    #[test]
    fn init_after_drop_reinitializes_owned_local() {
        let function = cfg_fixture();
        let place = PlacePath::root(LocalId(1));
        let ty = function.locals[1].ty.clone();
        let mut state = FlowState::default();
        state.places.insert(place.clone(), PlaceState::Initialized);
        let mut errors = Vec::new();

        transfer_event(
            &function,
            0,
            0,
            &OwnershipEvent::Drop {
                place: place.clone(),
                ty,
            },
            &mut state,
            &mut errors,
        );
        transfer_event(
            &function,
            0,
            1,
            &OwnershipEvent::Init {
                place: place.clone(),
            },
            &mut state,
            &mut errors,
        );

        assert!(errors.is_empty(), "{errors:#?}");
        assert_eq!(state.state_of(&place), PlaceState::Initialized);
    }

    #[test]
    fn nested_branch_move_joins_to_maybe_and_drop_cleans_the_remaining_path() {
        let function = cfg_fixture();
        let place = PlacePath::root(LocalId(1));
        let ty = function.locals[1].ty.clone();
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 1,
                        else_block: 2,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 3,
                        else_block: 4,
                    },
                },
                OwnershipBlock {
                    id: 2,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(5),
                },
                OwnershipBlock {
                    id: 3,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                        place: place.clone(),
                    })],
                    terminator: OwnershipTerminator::Jump(5),
                },
                OwnershipBlock {
                    id: 4,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(5),
                },
                OwnershipBlock {
                    id: 5,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place,
                        ty,
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };

        verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn nested_variant_patterns_assume_each_variant_before_moving_payload() {
        let mut function = cfg_fixture();
        let string_ty = Type::String;
        let result_ty = Type::Vega {
            head: "Result".to_string(),
            args: vec![string_ty.clone(), string_ty.clone()],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        };
        let option_ty = Type::Vega {
            head: "Option".to_string(),
            args: vec![result_ty],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        };
        function.params = vec![crate::verified_ir::FrontendParameter {
            local: LocalId(0),
            mode: ParamMode::Own,
        }];
        function.locals = vec![
            crate::verified_ir::FrontendLocal {
                id: LocalId(0),
                name: "nested".to_string(),
                ty: option_ty,
                mutable: true,
                parameter: Some(ParamMode::Own),
            },
            crate::verified_ir::FrontendLocal {
                id: LocalId(1),
                name: "message".to_string(),
                ty: string_ty,
                mutable: false,
                parameter: None,
            },
        ];
        function.expressions = vec![FrontendExpression {
            id: ValueId(0),
            ty: function.locals[0].ty.clone(),
            access: crate::verified_ir::FrontendAccess::Read,
            kind: FrontendExpressionKind::Local(LocalId(0)),
        }];
        function.body = vec![FrontendStatement {
            kind: FrontendStatementKind::Match {
                scrutinee: ValueId(0),
                arms: vec![
                    (
                        FrontendPattern::Variant {
                            name: "Some".to_string(),
                            args: vec![FrontendPattern::Variant {
                                name: "Err".to_string(),
                                args: vec![FrontendPattern::Bind(LocalId(1))],
                            }],
                        },
                        vec![FrontendStatement {
                            kind: FrontendStatementKind::Return(None),
                        }],
                    ),
                    (
                        FrontendPattern::Wildcard,
                        vec![FrontendStatement {
                            kind: FrontendStatementKind::Return(None),
                        }],
                    ),
                ],
            },
        }];

        let cfg = lower_function(&function, &[], &[]).expect("nested enum pattern CFG");
        let events = cfg
            .blocks
            .iter()
            .flat_map(|block| block.events())
            .collect::<Vec<_>>();
        let root = PlacePath::root(LocalId(0));
        let some_payload = root.project(Projection::VariantField {
            variant: "Some".to_string(),
            index: 0,
        });
        let err_payload = some_payload.project(Projection::VariantField {
            variant: "Err".to_string(),
            index: 0,
        });

        let outer_assume = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    OwnershipEvent::AssumeVariant { place, variant }
                        if *place == root && variant == "Some"
                )
            })
            .expect("Some discriminant proof");
        let inner_assume = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    OwnershipEvent::AssumeVariant { place, variant }
                        if *place == some_payload && variant == "Err"
                )
            })
            .expect("Err discriminant proof");
        let payload_move = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    OwnershipEvent::Move { place } if *place == err_payload
                )
            })
            .expect("nested Err payload move");
        assert!(outer_assume < inner_assume && inner_assume < payload_move);
        verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn partial_field_move_blocks_whole_value_but_allows_other_field_and_reinit() {
        let function = cfg_fixture();
        let root = PlacePath::root(LocalId(1));
        let field_a = root.project(Projection::Field("a".to_string()));
        let field_b = root.project(Projection::Field("b".to_string()));
        let mut state = FlowState::default();
        state.places.insert(root.clone(), PlaceState::Initialized);
        let mut errors = Vec::new();
        transfer_event(
            &function,
            0,
            0,
            &OwnershipEvent::Move {
                place: field_a.clone(),
            },
            &mut state,
            &mut errors,
        );
        assert!(errors.is_empty(), "{errors:#?}");
        assert!(!ensure_place_available(
            &state,
            &root,
            &function,
            0,
            1,
            &mut errors
        ));
        assert!(ensure_place_available(
            &state,
            &field_b,
            &function,
            0,
            2,
            &mut errors
        ));
        transfer_event(
            &function,
            0,
            3,
            &OwnershipEvent::Init { place: field_a },
            &mut state,
            &mut errors,
        );
        assert!(ensure_place_available(
            &state,
            &root,
            &function,
            0,
            4,
            &mut errors
        ));
    }

    #[test]
    fn drop_is_conditional_for_moved_places_but_rejects_double_drop() {
        let function = cfg_fixture();
        let root = PlacePath::root(LocalId(1));
        let ty = function.locals[1].ty.clone();

        let mut moved = FlowState::default();
        moved.places.insert(root.clone(), PlaceState::Moved);
        let mut moved_errors = Vec::new();
        transfer_event(
            &function,
            0,
            0,
            &OwnershipEvent::Drop {
                place: root.clone(),
                ty: ty.clone(),
            },
            &mut moved,
            &mut moved_errors,
        );
        assert!(moved_errors.is_empty(), "{moved_errors:#?}");
        assert_eq!(moved.state_of(&root), PlaceState::Moved);

        let mut initialized = FlowState::default();
        initialized
            .places
            .insert(root.clone(), PlaceState::Initialized);
        let mut errors = Vec::new();
        let drop = OwnershipEvent::Drop {
            place: root.clone(),
            ty,
        };
        transfer_event(&function, 0, 0, &drop, &mut initialized, &mut errors);
        assert!(errors.is_empty(), "{errors:#?}");
        transfer_event(&function, 0, 1, &drop, &mut initialized, &mut errors);
        assert!(
            errors.iter().any(|error| error.contains("doble Drop")),
            "{errors:#?}"
        );
    }

    #[test]
    fn verifier_requires_try_to_split_success_and_propagation_cleanup_paths() {
        let mut function = cfg_fixture();
        let result_ty = Type::Vega {
            head: "Result".to_string(),
            args: vec![Type::I64, Type::Resource("Error".to_string())],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        };
        function.locals.push(crate::verified_ir::FrontendLocal {
            id: LocalId(3),
            name: "result".to_string(),
            ty: result_ty.clone(),
            mutable: false,
            parameter: Some(ParamMode::Own),
        });
        function.params.push(crate::verified_ir::FrontendParameter {
            local: LocalId(3),
            mode: ParamMode::Own,
        });
        function.expressions.push(FrontendExpression {
            id: ValueId(2),
            ty: result_ty,
            access: crate::verified_ir::FrontendAccess::Read,
            kind: FrontendExpressionKind::Local(LocalId(3)),
        });
        function.expressions.push(FrontendExpression {
            id: ValueId(3),
            ty: Type::I64,
            access: crate::verified_ir::FrontendAccess::Read,
            kind: FrontendExpressionKind::Try(ValueId(2)),
        });
        function.body = vec![
            FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(3)),
            },
            FrontendStatement {
                kind: FrontendStatementKind::Return(None),
            },
        ];
        function.temporary_values = Vec::new();

        let cfg = lower_function(&function, &[], &[]).expect("lowering ?");
        assert!(cfg
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, OwnershipTerminator::Try { .. })));
        assert!(cfg
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, OwnershipTerminator::Propagate { .. })));
        let error_block = cfg
            .blocks
            .iter()
            .find(|block| matches!(&block.terminator, OwnershipTerminator::Propagate { .. }))
            .unwrap();
        assert!(matches!(
            error_block.terminator,
            OwnershipTerminator::Propagate {
                operand: ValueId(2),
                result: ValueId(3),
                ..
            }
        ));
        assert!(error_block
            .events()
            .any(|event| matches!(event, OwnershipEvent::EndBorrow { .. })));
        verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));

        let mut mismatched = cfg.clone();
        let try_block = mismatched
            .blocks
            .iter_mut()
            .find(|block| matches!(block.terminator, OwnershipTerminator::Try { .. }))
            .unwrap();
        if let OwnershipTerminator::Try { result, .. } = &mut try_block.terminator {
            *result = ValueId(99);
        }
        assert!(verify(&function, &mismatched)
            .unwrap_err()
            .iter()
            .any(|error| error.contains("ValueId resultado")));
    }

    #[test]
    fn end_borrow_if_active_is_safe_on_paths_without_that_loan() {
        let function = cfg_fixture();
        let mut empty = FlowState::default();
        let mut errors = Vec::new();
        transfer_event(
            &function,
            0,
            0,
            &OwnershipEvent::EndBorrowIfActive { loan: LoanId(99) },
            &mut empty,
            &mut errors,
        );
        assert!(errors.is_empty(), "{errors:#?}");

        let id = LoanId(3);
        let mut active = FlowState::default();
        active.loans.insert(
            id,
            ActiveLoan {
                origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
                kind: LoanKind::Shared,
                holder: Some(LocalId(2)),
                ids: BTreeSet::from([id]),
            },
        );
        transfer_event(
            &function,
            0,
            1,
            &OwnershipEvent::EndBorrowIfActive { loan: id },
            &mut active,
            &mut errors,
        );
        assert!(!active.loans.contains_key(&id));
        assert!(errors.is_empty(), "{errors:#?}");
    }
}
