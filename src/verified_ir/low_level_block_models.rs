#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BasicBlock {
    pub(crate) id: BlockId,
    pub(crate) instructions: Vec<Instruction>,
    pub(crate) terminator: Terminator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Terminator {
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
pub(crate) struct Function {
    pub(crate) name: String,
    pub(crate) params: Vec<Parameter>,
    pub(crate) return_type: Type,
    /// Locals are indexed by LocalId; parameters are aliases into this table.
    pub(crate) locals: Vec<LocalDecl>,
    pub(crate) entry: BlockId,
    /// Blocks are stored in dense BlockId order: blocks[n].id == BlockId(n).
    pub(crate) blocks: Vec<BasicBlock>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScalarLowLevelModule {
    pub(crate) functions: Vec<Function>,
}

use super::super::{BlockId, Instruction, LocalDecl, Type, ValueId};
use super::low_level_core_models::Parameter;
