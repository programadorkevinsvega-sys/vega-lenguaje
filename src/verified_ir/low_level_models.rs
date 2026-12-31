#[path = "low_level_block_models.rs"]
mod low_level_block_models;
#[path = "low_level_core_models.rs"]
mod low_level_core_models;

pub(crate) use low_level_block_models::{
    BasicBlock, Function, ResourceLowLevelBlock, ResourceLowLevelFunction, ResourceLowLevelModule,
    ScalarLowLevelModule, Terminator,
};
pub(crate) use low_level_core_models::{
    BinaryOp, BinarySemantics, Constant, Instruction, InstructionKind, LocalDecl, OverflowMode,
    Parameter, UnaryOp, ValueDef,
};
