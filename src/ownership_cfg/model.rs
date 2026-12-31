use crate::verified_ir::{FrontendPattern, LocalId, Type, ValueId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct LoanId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PlacePath {
    pub(crate) local: LocalId,
    pub(crate) projections: Vec<Projection>,
}

impl PlacePath {
    pub(crate) fn root(local: LocalId) -> Self {
        Self {
            local,
            projections: Vec::new(),
        }
    }

    pub(super) fn project(&self, projection: Projection) -> Self {
        let mut place = self.clone();
        place.projections.push(projection);
        place
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Projection {
    Field(String),
    /// Los índices dinámicos no se consideran disjuntos entre sí.
    DynamicIndex,
    VariantField {
        variant: String,
        index: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwnershipEvent {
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
pub(crate) enum OwnershipOperation {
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
pub(crate) enum OwnershipInstruction {
    Event(OwnershipEvent),
    Operation(OwnershipOperation),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnershipBlock {
    pub(crate) id: u32,
    /// Secuencia única: los efectos de ownership y las operaciones que los
    /// materializan conservan el orden de evaluación del programa fuente.
    pub(crate) instructions: Vec<OwnershipInstruction>,
    pub(crate) terminator: OwnershipTerminator,
}

impl OwnershipBlock {
    pub(crate) fn events(&self) -> impl Iterator<Item = &OwnershipEvent> {
        self.instructions
            .iter()
            .filter_map(|instruction| match instruction {
                OwnershipInstruction::Event(event) => Some(event),
                OwnershipInstruction::Operation(_) => None,
            })
    }

    #[cfg(test)]
    pub(crate) fn operations(&self) -> impl Iterator<Item = &OwnershipOperation> {
        self.instructions
            .iter()
            .filter_map(|instruction| match instruction {
                OwnershipInstruction::Operation(operation) => Some(operation),
                OwnershipInstruction::Event(_) => None,
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwnershipTerminator {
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
pub(crate) struct OwnershipCfg {
    pub(crate) entry: u32,
    pub(crate) blocks: Vec<OwnershipBlock>,
}
