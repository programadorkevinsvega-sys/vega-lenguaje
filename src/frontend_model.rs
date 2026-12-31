#[path = "verified_ir/frontend_models.rs"]
mod frontend_types;
#[path = "runtime_semantics/monomorphization.rs"]
pub(crate) mod monomorphization;
#[path = "ownership_cfg/model.rs"]
pub(crate) mod ownership_cfg;
#[path = "verified_ir/types_ids.rs"]
pub(crate) mod types_ids;

pub(crate) use self::ownership_cfg::OwnershipTerminator;
pub(crate) use frontend_types::*;
pub(crate) use types_ids::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValueDef {
    pub(crate) id: ValueId,
    pub(crate) ty: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    pub(crate) function: String,
    pub(crate) block: Option<BlockId>,
    pub(crate) instruction: Option<usize>,
    pub(crate) message: String,
}
