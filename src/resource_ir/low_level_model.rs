use super::{ResourceInstruction, ResourceModuleMetadata, ResourceValue};
use crate::frontend_model::{
    BlockId, FrontendParameter, LocalId, OwnershipTerminator, ParamMode, Type, ValueId,
};
use crate::owner_model::OwnerFunction;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResourceLowLevelModule {
    pub(crate) functions: Vec<ResourceLowLevelFunction>,
    pub(crate) metadata: ResourceModuleMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceLowLevelFunction {
    pub(crate) name: String,
    pub(crate) params: Vec<FrontendParameter>,
    pub(crate) generic_params: Vec<String>,
    pub(crate) generic_bounds: Vec<(String, Vec<String>)>,
    pub(crate) attributes: Vec<(String, Vec<String>)>,
    pub(crate) is_async: bool,
    pub(crate) return_type: Type,
    pub(crate) return_origin: Option<String>,
    pub(crate) owner_model: OwnerFunction,
    pub(crate) locals: Vec<(LocalId, Type, Option<ParamMode>)>,
    pub(crate) values: Vec<ResourceValue>,
    pub(crate) temporary_values: Vec<(ValueId, LocalId)>,
    pub(crate) blocks: Vec<ResourceLowLevelBlock>,
    pub(crate) entry: BlockId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceLowLevelBlock {
    pub(crate) id: BlockId,
    pub(crate) instructions: Vec<ResourceInstruction>,
    pub(crate) terminator: OwnershipTerminator,
}
