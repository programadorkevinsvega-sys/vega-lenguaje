//! Explicit resource/ownership IR derived from the verified typed frontend.
//!
//! This layer makes heap allocation, owner transfer, container element identity
//! and destruction visible to both native backends. It deliberately contains no
//! AST nodes and preserves the source ownership CFG block structure.

mod low_level;
mod lowering;
mod model;
mod support;
mod verification;

#[cfg(test)]
mod tests;

pub use low_level::{from_low_level, lower_to_low_level};
pub use lowering::lower;
pub use model::*;
use support::*;
pub use verification::verify;

pub fn lower_and_verify(
    module: &crate::verified_ir::FrontendModule,
) -> Result<ResourceSsaModule, Vec<ResourceIrError>> {
    let lowered = lower(module)?;
    verify(&lowered)?;
    Ok(lowered)
}
