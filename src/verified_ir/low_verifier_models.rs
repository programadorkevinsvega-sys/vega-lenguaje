#[derive(Clone, Debug)]
pub(super) struct Signature {
    pub(super) params: Vec<(Type, ParamMode)>,
    pub(super) return_type: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Definition {
    pub(super) ty_index: usize,
    pub(super) block: BlockId,
    pub(super) instruction: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalState {
    Uninitialized,
    Initialized,
    Unavailable,
    MaybeInitialized,
}

impl LocalState {
    pub(super) fn is_initialized(self) -> bool {
        matches!(self, Self::Initialized)
    }

    pub(super) fn is_definitely_uninitialized(self) -> bool {
        matches!(self, Self::Uninitialized | Self::Unavailable)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FlowState {
    pub(super) locals: Vec<LocalState>,
}

impl FlowState {
    pub(super) fn join(&self, other: &Self) -> Self {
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

        Self { locals }
    }
}

#[derive(Clone, Debug)]
pub(super) struct FunctionContext<'a> {
    pub(super) function: &'a Function,
    pub(super) signatures: &'a BTreeMap<String, Signature>,
    pub(super) definitions: BTreeMap<ValueId, Definition>,
    pub(super) value_types: Vec<Type>,
    pub(super) parameter_modes: BTreeMap<LocalId, ParamMode>,
    pub(super) successors: Vec<Vec<BlockId>>,
    pub(super) dominators: Vec<BTreeSet<BlockId>>,
}
use super::low_level_models::Function;
use super::BTreeSet;
use super::{BlockId, LocalId, ParamMode, Type, ValueId};
use std::collections::BTreeMap;
