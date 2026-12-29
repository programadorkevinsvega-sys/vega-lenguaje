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

include!("ownership_cfg/flow_state.rs");

include!("ownership_cfg/join_place_state.rs");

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

include!("ownership_cfg/builder_setup.rs");

include!("ownership_cfg/builder_lower.rs");

include!("ownership_cfg/builder_statements.rs");

include!("ownership_cfg/builder_control.rs");

include!("ownership_cfg/builder_patterns.rs");

include!("ownership_cfg/expression_eval.rs");

include!("ownership_cfg/expression_access.rs");

include!("ownership_cfg/borrow_origin.rs");

include!("ownership_cfg/liveness_insert.rs");

include!("ownership_cfg/edge_cleanup.rs");

include!("ownership_cfg/graph_instruction.rs");

include!("ownership_cfg/pattern_bindings.rs");

include!("ownership_cfg/cfg_successors.rs");

include!("ownership_cfg/cfg_redirect.rs");

include!("ownership_cfg/event_use_def.rs");

include!("ownership_cfg/cfg_liveness.rs");

include!("ownership_cfg/public_lower.rs");

include!("ownership_cfg/cfg_verifier.rs");

include!("ownership_cfg/terminator_targets.rs");

include!("ownership_cfg/place_prefix.rs");

include!("ownership_cfg/place_availability.rs");

include!("ownership_cfg/transfer_event.rs");

include!("ownership_cfg/loan_helpers.rs");

#[cfg(test)]
mod tests {
    include!("ownership_cfg/tests_support.rs");
    include!("ownership_cfg/tests_cases_1.rs");
    include!("ownership_cfg/tests_cases_2.rs");
    include!("ownership_cfg/tests_cases_3.rs");
    include!("ownership_cfg/tests_cases_4.rs");
    include!("ownership_cfg/tests_cases_5.rs");
    include!("ownership_cfg/tests_cases_6.rs");
}
