use crate::verified_ir::{LocalId, ParamMode, Type, ValueId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AllocationId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DynamicElementId {
    pub container: ValueId,
    pub ordinal: u32,
    pub role: ElementRole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElementRole {
    ListValue,
    MapKey,
    MapValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContainerKind {
    List,
    Map,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListOperation {
    Push,
    Insert,
    Remove,
    Pop,
    Clear,
    Truncate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListReadOperation {
    Get,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListReadSignature {
    pub container_type: Type,
    pub argument_types: Vec<Type>,
    pub result_type: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapOperation {
    Insert,
    Remove,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapReadOperation {
    Get,
    ContainsKey,
    Keys,
    Values,
    Len,
    IsEmpty,
}

/// Resource blocks use the explicit resource variants of the common low-level
/// instruction enum. Non-resource variants are rejected by `verify`.
pub type ResourceInstruction = crate::verified_ir::InstructionKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceBlock {
    pub id: u32,
    pub instructions: Vec<ResourceInstruction>,
    pub terminator: crate::ownership_cfg::OwnershipTerminator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceSsaFunction {
    pub name: String,
    pub params: Vec<crate::verified_ir::FrontendParameter>,
    pub generic_params: Vec<String>,
    pub generic_bounds: Vec<(String, Vec<String>)>,
    pub attributes: Vec<(String, Vec<String>)>,
    pub is_async: bool,
    pub return_type: Type,
    pub return_origin: Option<String>,
    pub owner_model: crate::owner_model::OwnerFunction,
    pub locals: Vec<(LocalId, Type, Option<ParamMode>)>,
    pub values: Vec<ResourceValue>,
    pub temporary_values: Vec<(ValueId, LocalId)>,
    pub blocks: Vec<ResourceBlock>,
    pub entry: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceAccess {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceCallable {
    Named(String),
    Value(ValueId),
    Method { receiver: ValueId, name: String },
}

/// Typed SSA value operation consumed by resource backends. This is lowered
/// from frontend expressions once and verified with the Resource CFG; codegen
/// never needs parser or AST nodes to rediscover the operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceValueOperation {
    Bool(bool),
    I64(i64),
    F64Bits(u64),
    String(String),
    Local(LocalId),
    Symbol(String),
    Unary {
        op: crate::verified_ir::UnaryOp,
        operand: ValueId,
    },
    Binary {
        op: crate::verified_ir::FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
    },
    Call {
        callee: ResourceCallable,
        arguments: Vec<ValueId>,
        argument_modes: Vec<ParamMode>,
        expected_argument_types: Vec<Type>,
        receiver_mode: Option<ParamMode>,
    },
    Field {
        base: ValueId,
        name: String,
    },
    Index {
        base: ValueId,
        index: ValueId,
    },
    Try(ValueId),
    Await(ValueId),
    Lambda {
        parameters: Vec<String>,
        body: ValueId,
    },
    List(Vec<ValueId>),
    Map(Vec<(ValueId, ValueId)>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceValue {
    pub id: ValueId,
    pub ty: Type,
    pub access: ResourceAccess,
    pub kind: ResourceValueOperation,
}

impl ResourceValue {
    pub fn from_frontend(expression: &crate::verified_ir::FrontendExpression) -> Self {
        use crate::verified_ir::{FrontendAccess, FrontendCallable, FrontendExpressionKind};
        let operation = match &expression.kind {
            FrontendExpressionKind::Bool(value) => ResourceValueOperation::Bool(*value),
            FrontendExpressionKind::I64(value) => ResourceValueOperation::I64(*value),
            FrontendExpressionKind::F64Bits(value) => ResourceValueOperation::F64Bits(*value),
            FrontendExpressionKind::String(value) => ResourceValueOperation::String(value.clone()),
            FrontendExpressionKind::Local(local) => ResourceValueOperation::Local(*local),
            FrontendExpressionKind::Symbol(name) => ResourceValueOperation::Symbol(name.clone()),
            FrontendExpressionKind::Unary { op, operand } => ResourceValueOperation::Unary {
                op: *op,
                operand: *operand,
            },
            FrontendExpressionKind::Binary { op, left, right } => ResourceValueOperation::Binary {
                op: *op,
                left: *left,
                right: *right,
            },
            FrontendExpressionKind::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } => ResourceValueOperation::Call {
                callee: match callee {
                    FrontendCallable::Named(name) => ResourceCallable::Named(name.clone()),
                    FrontendCallable::Value(value) => ResourceCallable::Value(*value),
                    FrontendCallable::Method { receiver, name } => ResourceCallable::Method {
                        receiver: *receiver,
                        name: name.clone(),
                    },
                },
                arguments: arguments.clone(),
                argument_modes: argument_modes.clone(),
                expected_argument_types: expected_argument_types.clone(),
                receiver_mode: *receiver_mode,
            },
            FrontendExpressionKind::Field { base, name } => ResourceValueOperation::Field {
                base: *base,
                name: name.clone(),
            },
            FrontendExpressionKind::Index { base, index } => ResourceValueOperation::Index {
                base: *base,
                index: *index,
            },
            FrontendExpressionKind::Try(value) => ResourceValueOperation::Try(*value),
            FrontendExpressionKind::Await(value) => ResourceValueOperation::Await(*value),
            FrontendExpressionKind::Lambda { parameters, body } => ResourceValueOperation::Lambda {
                parameters: parameters.clone(),
                body: *body,
            },
            FrontendExpressionKind::List(values) => ResourceValueOperation::List(values.clone()),
            FrontendExpressionKind::Map(entries) => ResourceValueOperation::Map(entries.clone()),
        };
        Self {
            id: expression.id,
            ty: expression.ty.clone(),
            access: match expression.access {
                FrontendAccess::Read => ResourceAccess::Read,
                FrontendAccess::Mut => ResourceAccess::Mut,
                FrontendAccess::Own => ResourceAccess::Own,
            },
            kind: operation,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceSsaModule {
    pub functions: Vec<ResourceSsaFunction>,
    /// Typed module facts consumed by resource backends. This is deliberately
    /// smaller than FrontendModule: it contains no expressions or statements.
    pub metadata: ResourceModuleMetadata,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceDeclarationKind {
    Import,
    Struct,
    Enum,
    Trait,
    Impl,
    Extern,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceDeclaration {
    pub kind: ResourceDeclarationKind,
    pub name: String,
    pub abi: Option<crate::verified_ir::FrontendAbi>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceTypeLayoutKind {
    Struct {
        fields: Vec<crate::verified_ir::LayoutField>,
    },
    Enum {
        variants: Vec<crate::verified_ir::LayoutVariant>,
    },
    Opaque {
        destructor: crate::verified_ir::DestructorContract,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceTypeLayout {
    pub name: String,
    pub generic_params: Vec<crate::verified_ir::LayoutGenericParameter>,
    pub derives_copy: bool,
    pub kind: ResourceTypeLayoutKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceExternalGeneric {
    pub name: String,
    pub generic_params: Vec<String>,
    pub parameter_types: Vec<Type>,
    pub return_type: Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceFromConversion {
    pub source: Type,
    pub destination: Type,
    pub function: String,
    pub parameter_mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceBorrowContract {
    pub callee: String,
    pub params: Vec<String>,
    pub return_origin: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceModuleMetadata {
    pub declarations: Vec<ResourceDeclaration>,
    pub layouts: Vec<ResourceTypeLayout>,
    pub external_calls: Vec<String>,
    pub external_generics: Vec<ResourceExternalGeneric>,
    pub from_conversions: Vec<ResourceFromConversion>,
    pub borrow_contracts: Vec<ResourceBorrowContract>,
    pub monomorphized_instances: Vec<crate::runtime_semantics::MonomorphizedInstance>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceIrError {
    pub function: String,
    pub message: String,
}
