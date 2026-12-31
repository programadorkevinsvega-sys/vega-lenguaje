use crate::resource_ir::ResourceInstruction;
use crate::verified_ir::{LocalId, ParamMode, Type, ValueId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AllocationId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DynamicElementId {
    pub(crate) container: ValueId,
    pub(crate) ordinal: u32,
    pub(crate) role: ElementRole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ElementRole {
    ListValue,
    MapKey,
    MapValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ContainerKind {
    List,
    Map,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ListOperation {
    Push,
    Insert,
    Remove,
    Pop,
    Clear,
    Truncate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ListReadOperation {
    Get,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListReadSignature {
    pub(crate) container_type: Type,
    pub(crate) argument_types: Vec<Type>,
    pub(crate) result_type: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum MapOperation {
    Insert,
    Remove,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum MapReadOperation {
    Get,
    ContainsKey,
    Keys,
    Values,
    Len,
    IsEmpty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceBlock {
    pub(crate) id: u32,
    pub(crate) instructions: Vec<ResourceInstruction>,
    pub(crate) terminator: crate::ownership_cfg::OwnershipTerminator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceSsaFunction {
    pub(crate) name: String,
    pub(crate) params: Vec<crate::verified_ir::FrontendParameter>,
    pub(crate) generic_params: Vec<String>,
    pub(crate) generic_bounds: Vec<(String, Vec<String>)>,
    pub(crate) attributes: Vec<(String, Vec<String>)>,
    pub(crate) is_async: bool,
    pub(crate) return_type: Type,
    pub(crate) return_origin: Option<String>,
    pub(crate) owner_model: crate::owner_model::OwnerFunction,
    pub(crate) locals: Vec<(LocalId, Type, Option<ParamMode>)>,
    pub(crate) values: Vec<ResourceValue>,
    pub(crate) temporary_values: Vec<(ValueId, LocalId)>,
    pub(crate) blocks: Vec<ResourceBlock>,
    pub(crate) entry: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResourceAccess {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResourceCallable {
    Named(String),
    Value(ValueId),
    Method { receiver: ValueId, name: String },
}

/// Typed SSA value operation consumed by resource backends. This is lowered
/// from frontend expressions once and verified with the Resource CFG; codegen
/// never needs parser or AST nodes to rediscover the operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResourceValueOperation {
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
pub(crate) struct ResourceValue {
    pub(crate) id: ValueId,
    pub(crate) ty: Type,
    pub(crate) access: ResourceAccess,
    pub(crate) kind: ResourceValueOperation,
}

impl ResourceValue {
    pub(crate) fn from_frontend(expression: &crate::verified_ir::FrontendExpression) -> Self {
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
pub(crate) struct ResourceSsaModule {
    pub(crate) functions: Vec<ResourceSsaFunction>,
    /// Typed module facts consumed by resource backends. This is deliberately
    /// smaller than FrontendModule: it contains no expressions or statements.
    pub(crate) metadata: ResourceModuleMetadata,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ResourceDeclarationKind {
    Import,
    Struct,
    Enum,
    Trait,
    Impl,
    Extern,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceDeclaration {
    pub(crate) kind: ResourceDeclarationKind,
    pub(crate) name: String,
    pub(crate) abi: Option<crate::verified_ir::FrontendAbi>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResourceTypeLayoutKind {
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
pub(crate) struct ResourceTypeLayout {
    pub(crate) name: String,
    pub(crate) generic_params: Vec<crate::verified_ir::LayoutGenericParameter>,
    pub(crate) derives_copy: bool,
    pub(crate) kind: ResourceTypeLayoutKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceExternalGeneric {
    pub(crate) name: String,
    pub(crate) generic_params: Vec<String>,
    pub(crate) parameter_types: Vec<Type>,
    pub(crate) return_type: Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceFromConversion {
    pub(crate) source: Type,
    pub(crate) destination: Type,
    pub(crate) function: String,
    pub(crate) parameter_mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceBorrowContract {
    pub(crate) callee: String,
    pub(crate) params: Vec<String>,
    pub(crate) return_origin: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResourceModuleMetadata {
    pub(crate) declarations: Vec<ResourceDeclaration>,
    pub(crate) layouts: Vec<ResourceTypeLayout>,
    pub(crate) external_calls: Vec<String>,
    pub(crate) external_generics: Vec<ResourceExternalGeneric>,
    pub(crate) from_conversions: Vec<ResourceFromConversion>,
    pub(crate) borrow_contracts: Vec<ResourceBorrowContract>,
    pub(crate) monomorphized_instances: Vec<crate::runtime_semantics::MonomorphizedInstance>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceIrError {
    pub(crate) function: String,
    pub(crate) message: String,
}
