//! Target-independent, verified Vega IR v0.
//!
//! This module is deliberately independent from the AST and from every code
//! generator. Frontends lower only after type/contract/ownership analysis;
//! scalar backends accept a ScalarLowLevelModule only after verify() succeeds.

pub(crate) use crate::frontend_model::types_ids;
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
mod value_instruction_support;
mod verification_entries;

pub(crate) use crate::frontend_model::UnaryOp;
pub(crate) use crate::frontend_model::{
    BlockId, BorrowKind, DestructorContract, LocalId, ParamMode, Type, ValueDef, ValueId,
    ValueOwnership,
};
pub(crate) use crate::frontend_model::{
    FrontendAbi, FrontendAccess, FrontendBinaryOp, FrontendBorrowContract, FrontendCallable,
    FrontendDeclaration, FrontendDeclarationKind, FrontendExpression, FrontendExpressionKind,
    FrontendExternalGeneric, FrontendFromConversion, FrontendFunction, FrontendLocal,
    FrontendModule, FrontendParameter, FrontendPattern, FrontendSpecialization, FrontendStatement,
    FrontendStatementKind, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField,
    LayoutGenericParameter, LayoutType, LayoutVariant,
};
pub(crate) use frontend_and_flow_models::Diagnostic;
pub(crate) use frontend_verifier::frontend_type_has_unknown;
pub(crate) use low_level_models::{
    BasicBlock, BinaryOp, BinarySemantics, Constant, Function, Instruction, InstructionKind,
    LocalDecl, OverflowMode, Parameter, ScalarLowLevelModule, Terminator,
};
#[cfg(test)]
pub(crate) use scalar_lowering::lower_scalar_frontend;
pub(crate) use scalar_lowering::{lower_scalar_frontend_if_applicable, ScalarLoweringOutcome};
#[cfg(test)]
pub(crate) use verification_entries::verify_frontend_with_target;
pub(crate) use verification_entries::{verify, verify_frontend};
#[cfg(test)]
#[path = "verified_ir/tests.rs"]
mod tests;
