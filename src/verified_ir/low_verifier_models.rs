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
                } else if left.is_definitely_uninitialized() && right.is_definitely_uninitialized()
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
