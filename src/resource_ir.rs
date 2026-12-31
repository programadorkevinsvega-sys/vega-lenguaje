//! Explicit resource/ownership IR derived from the verified typed frontend.
//!
//! This layer makes heap allocation, owner transfer, container element identity
//! and destruction visible to both native backends. It deliberately contains no
//! AST nodes and preserves the source ownership CFG block structure.

mod low_level;
mod low_level_model;
mod lowering;
mod model;
mod preservation;
mod resource_instruction;
mod value_graph;
pub(crate) use resource_instruction::*;
mod support;
mod verification;

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use low_level::from_low_level;
pub(crate) use low_level::lower_to_low_level;
pub(crate) use low_level_model::{
    ResourceLowLevelBlock, ResourceLowLevelFunction, ResourceLowLevelModule,
};
pub(crate) use lowering::lower;
pub(crate) use model::*;
pub(crate) use preservation::verify_frontend_relation;
pub(crate) use preservation::verify_resource_low_level_relation;
use support::*;
pub(crate) use verification::verify;

pub(crate) fn lower_and_verify(
    module: &crate::frontend_model::FrontendModule,
) -> Result<ResourceSsaModule, Vec<ResourceIrError>> {
    let lowered = lower(module)?;
    verify(&lowered)?;
    verify_frontend_relation(module, &lowered)?;
    Ok(lowered)
}
