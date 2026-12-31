//! Target-independent, verified Vega IR v0.
//!
//! This module is deliberately independent from the AST and from every code
//! generator. Frontends lower only after type/contract/ownership analysis;
//! scalar backends accept a ScalarLowLevelModule only after verify() succeeds.

use std::collections::BTreeSet;
mod cfg_support;
mod flow_verifier;
mod frontend_and_flow_models;
mod frontend_statements;
mod frontend_support_and_binary;
mod frontend_verifier;
mod low_level_models;
mod low_verifier_core;
mod low_verifier_models;
mod scalar_lowering;
mod types_ids;
mod value_instruction_support;
mod verification_entries;

pub(crate) use frontend_and_flow_models::{
    DestructorContract, Diagnostic, FrontendAbi, FrontendAccess, FrontendBinaryOp,
    FrontendBorrowContract, FrontendCallable, FrontendDeclaration, FrontendDeclarationKind,
    FrontendExpression, FrontendExpressionKind, FrontendExternalGeneric, FrontendFromConversion,
    FrontendFunction, FrontendLocal, FrontendModule, FrontendParameter, FrontendPattern,
    FrontendSpecialization, FrontendStatement, FrontendStatementKind, FrontendTypeLayout,
    FrontendTypeLayoutKind, LayoutField, LayoutGenericParameter, LayoutType, LayoutVariant,
};
pub(crate) use frontend_verifier::frontend_type_has_unknown;
pub(crate) use low_level_models::{
    BasicBlock, BinaryOp, BinarySemantics, Constant, Function, Instruction, InstructionKind,
    LocalDecl, OverflowMode, Parameter, ResourceLowLevelBlock, ResourceLowLevelFunction,
    ResourceLowLevelModule, ScalarLowLevelModule, Terminator, UnaryOp, ValueDef,
};
pub(crate) use scalar_lowering::lower_scalar_frontend;
pub(crate) use types_ids::{
    BlockId, BorrowKind, LocalId, ParamMode, Type, ValueId, ValueOwnership,
};
#[cfg(test)]
pub(crate) use verification_entries::verify_frontend_with_target;
pub(crate) use verification_entries::{verify, verify_frontend, verify_with_resources};
#[cfg(test)]
#[path = "verified_ir/tests.rs"]
mod tests;
