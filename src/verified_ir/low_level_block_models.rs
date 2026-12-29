#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminator {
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
pub struct Function {
    pub name: String,
    pub params: Vec<Parameter>,
    pub return_type: Type,
    /// Locals are indexed by LocalId; parameters are aliases into this table.
    pub locals: Vec<LocalDecl>,
    pub entry: BlockId,
    /// Blocks are stored in dense BlockId order: blocks[n].id == BlockId(n).
    pub blocks: Vec<BasicBlock>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Module {
    /// Low-level CFG functions used by hand-authored IR fixtures and future
    /// backend lowering.
    pub functions: Vec<Function>,
    /// Structured, typed mirror lowered from a source Program. Backends are
    /// gated on this module's independent verification during the migration.
    pub frontend: Option<FrontendModule>,
    /// Canonical Resource SSA linked to this exact verified module after the
    /// resource lowering gate. Scalar SSA and resource operations therefore
    /// travel as one immutable backend input rather than as unrelated values.
    pub resource_ssa: Option<crate::resource_ir::ResourceSsaModule>,
    /// Explicit resource instructions in the low-level module CFG, produced
    /// by the verified Resource SSA transformation.
    pub resource_low_level: Option<ResourceLowLevelModule>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceLowLevelModule {
    pub functions: Vec<ResourceLowLevelFunction>,
    pub metadata: crate::resource_ir::ResourceModuleMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceLowLevelFunction {
    pub name: String,
    pub params: Vec<FrontendParameter>,
    pub generic_params: Vec<String>,
    pub generic_bounds: Vec<(String, Vec<String>)>,
    pub attributes: Vec<(String, Vec<String>)>,
    pub is_async: bool,
    pub return_type: Type,
    pub return_origin: Option<String>,
    pub owner_model: crate::owner_model::OwnerFunction,
    pub locals: Vec<(LocalId, Type, Option<ParamMode>)>,
    pub values: Vec<crate::resource_ir::ResourceValue>,
    pub temporary_values: Vec<(ValueId, LocalId)>,
    pub blocks: Vec<ResourceLowLevelBlock>,
    pub entry: BlockId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceLowLevelBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: crate::ownership_cfg::OwnershipTerminator,
}
