//! Explicit resource/ownership IR derived from the verified typed frontend.
//!
//! This layer makes heap allocation, owner transfer, container element identity
//! and destruction visible to both native backends. It deliberately contains no
//! AST nodes and preserves the source ownership CFG block structure.

use std::collections::BTreeSet;

use crate::ownership_cfg::{OwnershipEvent, OwnershipInstruction, OwnershipOperation};
use crate::verified_ir::{
    FrontendCallable, FrontendExpressionKind, FrontendFunction, FrontendModule, FrontendTypeLayout,
    LocalId, ParamMode, Type, ValueId,
};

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

fn module_metadata(source: &FrontendModule) -> ResourceModuleMetadata {
    use crate::verified_ir::{FrontendDeclarationKind as Decl, FrontendTypeLayoutKind as Layout};
    ResourceModuleMetadata {
        declarations: source
            .declarations
            .iter()
            .map(|item| ResourceDeclaration {
                kind: match item.kind {
                    Decl::Import => ResourceDeclarationKind::Import,
                    Decl::Struct => ResourceDeclarationKind::Struct,
                    Decl::Enum => ResourceDeclarationKind::Enum,
                    Decl::Trait => ResourceDeclarationKind::Trait,
                    Decl::Impl => ResourceDeclarationKind::Impl,
                    Decl::Extern => ResourceDeclarationKind::Extern,
                },
                name: item.name.clone(),
                abi: item.abi,
            })
            .collect(),
        layouts: source
            .layouts
            .iter()
            .map(|layout| ResourceTypeLayout {
                name: layout.name.clone(),
                generic_params: layout.generic_params.clone(),
                derives_copy: layout.derives_copy,
                kind: match &layout.kind {
                    Layout::Struct { fields } => ResourceTypeLayoutKind::Struct {
                        fields: fields.clone(),
                    },
                    Layout::Enum { variants } => ResourceTypeLayoutKind::Enum {
                        variants: variants.clone(),
                    },
                    Layout::Opaque { destructor } => ResourceTypeLayoutKind::Opaque {
                        destructor: destructor.clone(),
                    },
                },
            })
            .collect(),
        external_calls: source.external_calls.clone(),
        external_generics: source
            .external_generics
            .iter()
            .map(|item| ResourceExternalGeneric {
                name: item.name.clone(),
                generic_params: item.generic_params.clone(),
                parameter_types: item.parameter_types.clone(),
                return_type: item.return_type.clone(),
            })
            .collect(),
        from_conversions: source
            .from_conversions
            .iter()
            .map(|item| ResourceFromConversion {
                source: item.source.clone(),
                destination: item.destination.clone(),
                function: item.function.clone(),
                parameter_mode: item.parameter_mode,
            })
            .collect(),
        borrow_contracts: source
            .borrow_contracts
            .iter()
            .map(|item| ResourceBorrowContract {
                callee: item.callee.clone(),
                params: item.params.clone(),
                return_origin: item.return_origin.clone(),
            })
            .collect(),
        monomorphized_instances: source.monomorphized_instances.clone(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceIrError {
    pub function: String,
    pub message: String,
}

fn type_head(ty: &Type) -> Option<&str> {
    match ty {
        Type::Vega { head, .. } => Some(head),
        Type::Resource(name) => Some(name),
        _ => None,
    }
}

fn resource_owner(ty: &Type) -> bool {
    ty.is_resource()
        || matches!(
            type_head(ty),
            Some("List" | "Map" | "Option" | "Result" | "Shared" | "Weak" | "Mutex")
        )
}

fn substitute_layout_parameters(
    ty: &crate::verified_ir::LayoutType,
    substitutions: &std::collections::BTreeMap<String, crate::verified_ir::LayoutType>,
) -> Option<crate::verified_ir::LayoutType> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Parameter(name) => substitutions.get(name).cloned(),
        LayoutType::Named { name, args } => Some(LayoutType::Named {
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| substitute_layout_parameters(argument, substitutions))
                .collect::<Option<Vec<_>>>()?,
        }),
        other => Some(other.clone()),
    }
}

fn concrete_struct_field_types(
    layout: &ResourceTypeLayout,
    ty: &Type,
) -> Option<Vec<crate::verified_ir::LayoutType>> {
    let ResourceTypeLayoutKind::Struct { fields } = &layout.kind else {
        return None;
    };
    let Type::Vega { head, args, .. } = ty else {
        return None;
    };
    if head != &layout.name || args.len() != layout.generic_params.len() {
        return None;
    }
    let substitutions = layout
        .generic_params
        .iter()
        .zip(args)
        .map(|(parameter, argument)| {
            Some((
                parameter.name.clone(),
                crate::drop_glue::layout_type_from_ir_type(argument).ok()?,
            ))
        })
        .collect::<Option<std::collections::BTreeMap<_, _>>>()?;
    fields
        .iter()
        .map(|field| substitute_layout_parameters(&field.ty, &substitutions))
        .collect()
}

fn allocation_id(function_index: usize, value: ValueId) -> AllocationId {
    AllocationId(((function_index as u64) << 32) | u64::from(value.0))
}

fn string_payload(value: &str) -> Result<(Vec<u8>, u32), String> {
    let bytes = value.as_bytes().to_vec();
    let byte_len = u32::try_from(bytes.len())
        .map_err(|_| "String literal excede el límite de IR".to_string())?;
    Ok((bytes, byte_len))
}

fn verify_string_owner(
    function: &ResourceSsaFunction,
    value: ValueId,
    owner_slot: Option<LocalId>,
) -> Result<(), String> {
    let binding = function
        .owner_model
        .value_bindings
        .iter()
        .find(|binding| binding.value == value)
        .ok_or_else(|| format!("String ValueId {} no tiene binding de propietario", value.0))?;
    if binding.ty != Type::String {
        return Err(format!(
            "String ValueId {} tiene binding de tipo incompatible",
            value.0
        ));
    }
    let owner = binding.owner.ok_or_else(|| {
        format!(
            "String ValueId {} perdió su OwnerId en Resource SSA",
            value.0
        )
    })?;
    let definition = function
        .owner_model
        .definitions
        .iter()
        .find(|definition| definition.id == owner)
        .ok_or_else(|| format!("String ValueId {} referencia OwnerId inexistente", value.0))?;
    if definition.ty != Type::String
        || definition.origin != (crate::owner_model::OwnerOrigin::SsaValue { value })
    {
        return Err(format!(
            "String ValueId {} no conserva su definición propietaria canónica",
            value.0
        ));
    }
    let expected = owner_slot
        .map(crate::owner_model::OwnerLocation::Local)
        .unwrap_or(crate::owner_model::OwnerLocation::Temporary(value));
    if binding.location != expected || definition.location != expected {
        return Err(format!(
            "String ValueId {} no conserva la ubicación del propietario {:?}",
            value.0, expected
        ));
    }
    Ok(())
}

fn verify_container_owner(
    function: &ResourceSsaFunction,
    value: ValueId,
    owner_slot: Option<LocalId>,
    kind: ContainerKind,
) -> Result<(), String> {
    let expected_head = match kind {
        ContainerKind::List => "List",
        ContainerKind::Map => "Map",
    };
    let binding = function
        .owner_model
        .value_bindings
        .iter()
        .find(|binding| binding.value == value)
        .ok_or_else(|| {
            format!(
                "{expected_head} ValueId {} no tiene binding de propietario",
                value.0
            )
        })?;
    if type_head(&binding.ty) != Some(expected_head) || !resource_owner(&binding.ty) {
        return Err(format!(
            "{expected_head} ValueId {} tiene tipo o clasificación de propiedad incompatible",
            value.0
        ));
    }
    let owner = binding.owner.ok_or_else(|| {
        format!("{expected_head} ValueId {} no tiene OwnerId; una colección propietaria no puede ser una vista", value.0)
    })?;
    let definition = function
        .owner_model
        .definitions
        .iter()
        .find(|definition| definition.id == owner)
        .ok_or_else(|| {
            format!(
                "{expected_head} ValueId {} referencia OwnerId inexistente",
                value.0
            )
        })?;
    let expected = owner_slot
        .map(crate::owner_model::OwnerLocation::Local)
        .unwrap_or(crate::owner_model::OwnerLocation::Temporary(value));
    if definition.ty != binding.ty
        || definition.origin != (crate::owner_model::OwnerOrigin::SsaValue { value })
        || binding.location != expected
        || definition.location != expected
    {
        return Err(format!(
            "{expected_head} ValueId {} no conserva su definición, ubicación y OwnerId canónicos",
            value.0
        ));
    }
    Ok(())
}

fn mutation_element_id(container: ValueId, call: ValueId, role: ElementRole) -> DynamicElementId {
    DynamicElementId {
        container,
        ordinal: call.0,
        role,
    }
}

fn expression(
    function: &FrontendFunction,
    id: ValueId,
) -> Result<&crate::verified_ir::FrontendExpression, String> {
    function
        .expressions
        .get(id.0 as usize)
        .filter(|expression| expression.id == id)
        .ok_or_else(|| format!("ValueId {} no existe", id.0))
}

fn emit_value(
    function: &FrontendFunction,
    function_index: usize,
    owner_model: &crate::owner_model::OwnerFunction,
    id: ValueId,
    emitted: &mut BTreeSet<ValueId>,
    output: &mut Vec<ResourceInstruction>,
) -> Result<(), String> {
    if !emitted.insert(id) {
        return Ok(());
    }
    let expr = expression(function, id)?;
    let mut children = Vec::new();
    match &expr.kind {
        FrontendExpressionKind::Unary { operand, .. }
        | FrontendExpressionKind::Try(operand)
        | FrontendExpressionKind::Await(operand) => children.push(*operand),
        FrontendExpressionKind::Binary { left, right, .. } => {
            children.extend([*left, *right]);
        }
        FrontendExpressionKind::Call {
            callee, arguments, ..
        } => {
            if let FrontendCallable::Method { receiver, .. } = callee {
                children.push(*receiver);
            }
            children.extend(arguments.iter().copied());
        }
        FrontendExpressionKind::Field { base, .. } => children.push(*base),
        FrontendExpressionKind::Index { base, index } => children.extend([*base, *index]),
        FrontendExpressionKind::Lambda { body, .. } => children.push(*body),
        FrontendExpressionKind::List(items) => children.extend(items.iter().copied()),
        FrontendExpressionKind::Map(entries) => {
            for (key, value) in entries {
                children.extend([*key, *value]);
            }
        }
        _ => {}
    }
    for child in children {
        emit_value(
            function,
            function_index,
            owner_model,
            child,
            emitted,
            output,
        )?;
    }

    let owner_slot = function
        .temporary_values
        .iter()
        .find_map(|(value, local)| (*value == id).then_some(*local));

    match &expr.kind {
        FrontendExpressionKind::String(value) => {
            if expr.ty != Type::String {
                return Err(format!(
                    "literal String con tipo de recurso incompatible en ValueId {}",
                    id.0
                ));
            }
            let (bytes, byte_len) = string_payload(value)?;
            let owner = owner_model
                .value_bindings
                .iter()
                .find(|binding| binding.value == id && binding.ty == Type::String)
                .and_then(|binding| binding.owner)
                .ok_or_else(|| {
                    format!(
                        "String ValueId {} sin OwnerId canónico al bajar Resource SSA",
                        id.0
                    )
                })?;
            output.push(ResourceInstruction::AllocateString {
                allocation: allocation_id(function_index, id),
                value: id,
                owner_slot,
                owner,
                bytes,
                byte_len,
                capacity: byte_len,
            });
        }
        FrontendExpressionKind::List(items) => {
            if type_head(&expr.ty) != Some("List") {
                return Err(format!(
                    "literal List con tipo incompatible en ValueId {}",
                    id.0
                ));
            }
            output.push(ResourceInstruction::Allocate {
                allocation: allocation_id(function_index, id),
                value: id,
                owner_slot,
                kind: ContainerKind::List,
                capacity: u32::try_from(items.len())
                    .map_err(|_| "List literal excede el límite de IR".to_string())?,
            });
            for (ordinal, element) in items.iter().enumerate() {
                output.push(ResourceInstruction::ListInsert {
                    container: id,
                    element: *element,
                    id: DynamicElementId {
                        container: id,
                        ordinal: u32::try_from(ordinal)
                            .map_err(|_| "demasiados elementos en List".to_string())?,
                        role: ElementRole::ListValue,
                    },
                });
            }
        }
        FrontendExpressionKind::Map(entries) => {
            if type_head(&expr.ty) != Some("Map") {
                return Err(format!(
                    "literal Map con tipo incompatible en ValueId {}",
                    id.0
                ));
            }
            output.push(ResourceInstruction::Allocate {
                allocation: allocation_id(function_index, id),
                value: id,
                owner_slot,
                kind: ContainerKind::Map,
                capacity: u32::try_from(entries.len())
                    .map_err(|_| "Map literal excede el límite de IR".to_string())?,
            });
            for (ordinal, (key, value)) in entries.iter().enumerate() {
                let ordinal =
                    u32::try_from(ordinal).map_err(|_| "demasiadas entradas en Map".to_string())?;
                output.push(ResourceInstruction::MapInsert {
                    container: id,
                    key: *key,
                    value: *value,
                    key_id: DynamicElementId {
                        container: id,
                        ordinal,
                        role: ElementRole::MapKey,
                    },
                    value_id: DynamicElementId {
                        container: id,
                        ordinal,
                        role: ElementRole::MapValue,
                    },
                });
            }
        }
        FrontendExpressionKind::Call {
            callee: FrontendCallable::Named(name),
            arguments,
            ..
        } if matches!(&expr.ty, Type::Vega { head, args, ownership: crate::verified_ir::ValueOwnership::Owned } if head == "Result" && args.len() == 2 && matches!(name.as_str(), "Ok" | "Err")) =>
        {
            let payload = arguments.first().copied().ok_or_else(|| {
                format!(
                    "constructor Result::{} sin payload en ValueId {}",
                    name, id.0
                )
            })?;
            if arguments.len() != 1 {
                return Err(format!(
                    "constructor Result::{} requiere exactamente un payload",
                    name
                ));
            }
            output.push(ResourceInstruction::ConstructResult {
                value: id,
                variant: name.clone(),
                payload,
                owner_slot,
            });
        }
        FrontendExpressionKind::Call {
            callee: FrontendCallable::Named(name),
            arguments,
            ..
        } if matches!(&expr.ty, Type::Vega { head, ownership: crate::verified_ir::ValueOwnership::Owned, .. } if head == name) =>
        {
            output.push(ResourceInstruction::ConstructStruct {
                value: id,
                name: name.clone(),
                arguments: arguments.clone(),
                owner_slot,
            });
        }
        FrontendExpressionKind::Call {
            callee: FrontendCallable::Method { receiver, name },
            arguments,
            receiver_mode,
            ..
        } => {
            let receiver_type = &expression(function, *receiver)?.ty;
            if type_head(receiver_type) == Some("List")
                && *receiver_mode == Some(ParamMode::Read)
                && name == "clone"
            {
                output.push(ResourceInstruction::ListClone {
                    call: id,
                    source: *receiver,
                    owner_slot,
                });
                return Ok(());
            }
            if type_head(receiver_type) == Some("Map")
                && *receiver_mode == Some(ParamMode::Read)
                && name == "clone"
            {
                output.push(ResourceInstruction::MapClone {
                    call: id,
                    source: *receiver,
                    owner_slot,
                });
                return Ok(());
            }
            match (type_head(receiver_type), *receiver_mode, name.as_str()) {
                (Some("List"), Some(ParamMode::Mut | ParamMode::Own), "push" | "append") => {
                    let inserted_id = arguments
                        .first()
                        .map(|_| mutation_element_id(*receiver, id, ElementRole::ListValue));
                    output.push(ResourceInstruction::ListMutate {
                        call: id,
                        container: *receiver,
                        operation: ListOperation::Push,
                        arguments: arguments.clone(),
                        inserted_id,
                    });
                }
                (Some("List"), Some(ParamMode::Mut | ParamMode::Own), "insert") => {
                    let inserted_id = (arguments.len() >= 2).then_some(mutation_element_id(
                        *receiver,
                        id,
                        ElementRole::ListValue,
                    ));
                    output.push(ResourceInstruction::ListMutate {
                        call: id,
                        container: *receiver,
                        operation: ListOperation::Insert,
                        arguments: arguments.clone(),
                        inserted_id,
                    });
                }
                (Some("List"), Some(ParamMode::Mut | ParamMode::Own), "remove") => {
                    output.push(ResourceInstruction::ListMutate {
                        call: id,
                        container: *receiver,
                        operation: ListOperation::Remove,
                        arguments: arguments.clone(),
                        inserted_id: None,
                    });
                }
                (Some("List"), Some(ParamMode::Mut | ParamMode::Own), "pop") => {
                    output.push(ResourceInstruction::ListMutate {
                        call: id,
                        container: *receiver,
                        operation: ListOperation::Pop,
                        arguments: arguments.clone(),
                        inserted_id: None,
                    });
                }
                (Some("List"), Some(ParamMode::Mut | ParamMode::Own), "clear") => {
                    output.push(ResourceInstruction::ListMutate {
                        call: id,
                        container: *receiver,
                        operation: ListOperation::Clear,
                        arguments: arguments.clone(),
                        inserted_id: None,
                    });
                }
                (Some("List"), Some(ParamMode::Mut | ParamMode::Own), "truncate") => {
                    output.push(ResourceInstruction::ListMutate {
                        call: id,
                        container: *receiver,
                        operation: ListOperation::Truncate,
                        arguments: arguments.clone(),
                        inserted_id: None,
                    });
                }
                (Some("List"), Some(ParamMode::Read), "get")
                    if matches!(receiver_type, Type::Vega { head, args, .. }
                        if head == "List" && args.as_slice() == [Type::I64]) =>
                {
                    output.push(ResourceInstruction::ListRead {
                        call: id,
                        container: *receiver,
                        operation: ListReadOperation::Get,
                        arguments: arguments.clone(),
                        signature: ListReadSignature {
                            container_type: receiver_type.clone(),
                            argument_types: arguments
                                .iter()
                                .map(|argument| {
                                    expression(function, *argument).map(|value| value.ty.clone())
                                })
                                .collect::<Result<_, _>>()?,
                            result_type: expression(function, id)?.ty.clone(),
                        },
                    });
                }
                (Some("Map"), Some(ParamMode::Mut | ParamMode::Own), "insert") => {
                    let ids = (arguments.len() == 2).then_some((
                        mutation_element_id(*receiver, id, ElementRole::MapKey),
                        mutation_element_id(*receiver, id, ElementRole::MapValue),
                    ));
                    output.push(ResourceInstruction::MapMutate {
                        call: id,
                        container: *receiver,
                        operation: MapOperation::Insert,
                        arguments: arguments.clone(),
                        inserted_key_id: ids.map(|pair| pair.0),
                        inserted_value_id: ids.map(|pair| pair.1),
                    });
                }
                (Some("Map"), Some(ParamMode::Mut | ParamMode::Own), "remove") => {
                    output.push(ResourceInstruction::MapMutate {
                        call: id,
                        container: *receiver,
                        operation: MapOperation::Remove,
                        arguments: arguments.clone(),
                        inserted_key_id: None,
                        inserted_value_id: None,
                    });
                }
                (Some("Map"), Some(ParamMode::Mut | ParamMode::Own), "clear") => {
                    output.push(ResourceInstruction::MapMutate {
                        call: id,
                        container: *receiver,
                        operation: MapOperation::Clear,
                        arguments: arguments.clone(),
                        inserted_key_id: None,
                        inserted_value_id: None,
                    });
                }
                (Some("Map"), Some(ParamMode::Read), "get") => {
                    output.push(ResourceInstruction::MapRead {
                        call: id,
                        container: *receiver,
                        operation: MapReadOperation::Get,
                        arguments: arguments.clone(),
                    });
                }
                (Some("Map"), Some(ParamMode::Read), "contains_key") => {
                    output.push(ResourceInstruction::MapRead {
                        call: id,
                        container: *receiver,
                        operation: MapReadOperation::ContainsKey,
                        arguments: arguments.clone(),
                    });
                }
                (Some("Map"), Some(ParamMode::Read), "keys") => {
                    output.push(ResourceInstruction::MapRead {
                        call: id,
                        container: *receiver,
                        operation: MapReadOperation::Keys,
                        arguments: arguments.clone(),
                    });
                }
                (Some("Map"), Some(ParamMode::Read), "values") => {
                    output.push(ResourceInstruction::MapRead {
                        call: id,
                        container: *receiver,
                        operation: MapReadOperation::Values,
                        arguments: arguments.clone(),
                    });
                }
                (Some("Map"), Some(ParamMode::Read), "len") => {
                    output.push(ResourceInstruction::MapRead {
                        call: id,
                        container: *receiver,
                        operation: MapReadOperation::Len,
                        arguments: arguments.clone(),
                    });
                }
                (Some("Map"), Some(ParamMode::Read), "is_empty") => {
                    output.push(ResourceInstruction::MapRead {
                        call: id,
                        container: *receiver,
                        operation: MapReadOperation::IsEmpty,
                        arguments: arguments.clone(),
                    });
                }
                (Some("List"), Some(ParamMode::Mut | ParamMode::Own), _)
                | (Some("Map"), Some(ParamMode::Mut | ParamMode::Own), _) => {
                    return Err(format!(
                        "mutación de contenedor no modelada: {}.{}",
                        type_head(receiver_type).unwrap_or("container"),
                        name
                    ));
                }
                _ => {}
            }
        }
        _ => {}
    }
    Ok(())
}

fn lower_function(
    function: &FrontendFunction,
    function_index: usize,
    layouts: &[FrontendTypeLayout],
    external_calls: &[String],
) -> Result<ResourceSsaFunction, String> {
    let owner_function_index = u32::try_from(function_index).map_err(|_| {
        "demasiadas funciones para el espacio de identidades de propietarios".to_string()
    })?;
    let owner_model = crate::owner_model::lower_function_for_resource(
        function,
        owner_function_index,
        layouts,
        external_calls,
    )?;
    let mut blocks = Vec::with_capacity(function.ownership_cfg.blocks.len());
    // A frontend ValueId is one SSA definition even when several CFG blocks
    // consume it (notably loop conditions and branch joins).
    let mut emitted = BTreeSet::new();
    for block in &function.ownership_cfg.blocks {
        let mut instructions = Vec::new();
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            match instruction {
                OwnershipInstruction::Event(event) => match event {
                    OwnershipEvent::Init { place } => {
                        instructions.push(ResourceInstruction::InitializeOwner {
                            place: place.clone(),
                        })
                    }
                    OwnershipEvent::Read { place } => {
                        instructions.push(ResourceInstruction::ReadOwner {
                            place: place.clone(),
                        })
                    }
                    OwnershipEvent::Move { place } => {
                        instructions.push(ResourceInstruction::MoveOwner {
                            place: place.clone(),
                        })
                    }
                    OwnershipEvent::BorrowShared { origin, .. } => {
                        instructions.push(ResourceInstruction::BorrowOwner {
                            place: origin.clone(),
                            mutable: false,
                        })
                    }
                    OwnershipEvent::BorrowMut { origin, .. } => {
                        instructions.push(ResourceInstruction::BorrowOwner {
                            place: origin.clone(),
                            mutable: true,
                        })
                    }
                    OwnershipEvent::EndBorrow { loan }
                    | OwnershipEvent::EndBorrowIfActive { loan } => {
                        instructions.push(ResourceInstruction::EndResourceBorrow { loan: *loan })
                    }
                    OwnershipEvent::Drop { place, ty } => {
                        if ty == &Type::String {
                            let next_operation = block.instructions[instruction_index + 1..]
                                .iter()
                                .find_map(|instruction| match instruction {
                                    OwnershipInstruction::Operation(operation) => Some(operation),
                                    OwnershipInstruction::Event(_) => None,
                                });
                            if let Some(OwnershipOperation::AssignLocal { local, value }) =
                                next_operation
                            {
                                if local == &place.local {
                                    emit_value(
                                        function,
                                        function_index,
                                        &owner_model,
                                        *value,
                                        &mut emitted,
                                        &mut instructions,
                                    )?;
                                    instructions.push(ResourceInstruction::Evaluate(*value));
                                }
                            }
                        }
                        instructions.push(ResourceInstruction::DropOwner {
                            place: place.clone(),
                            ty: ty.clone(),
                            conditional: true,
                        })
                    }
                    OwnershipEvent::AssumeVariant { place, variant } => {
                        instructions.push(ResourceInstruction::AssumeVariant {
                            place: place.clone(),
                            variant: variant.clone(),
                        })
                    }
                },
                OwnershipInstruction::Operation(operation) => match operation {
                    OwnershipOperation::Declare { local, value } => {
                        emit_value(
                            function,
                            function_index,
                            &owner_model,
                            *value,
                            &mut emitted,
                            &mut instructions,
                        )?;
                        let local_ty = &function
                            .locals
                            .get(local.0 as usize)
                            .ok_or_else(|| format!("LocalId {} inexistente en Declare", local.0))?
                            .ty;
                        let value_ty = &expression(function, *value)?.ty;
                        if resource_owner(local_ty) || resource_owner(value_ty) {
                            instructions.push(ResourceInstruction::AssignOwner {
                                local: *local,
                                value: *value,
                                replaces_owner: false,
                            });
                        } else {
                            if local_ty != value_ty {
                                return Err(format!(
                                    "Declare de LocalId {} tiene tipos incompatibles: {:?} <- {:?}",
                                    local.0, local_ty, value_ty
                                ));
                            }
                            instructions.push(ResourceInstruction::AssignLocal {
                                local: *local,
                                value: *value,
                            });
                        }
                    }
                    OwnershipOperation::AssignLocal { local, value } => {
                        emit_value(
                            function,
                            function_index,
                            &owner_model,
                            *value,
                            &mut emitted,
                            &mut instructions,
                        )?;
                        let local_ty = &function
                            .locals
                            .get(local.0 as usize)
                            .ok_or_else(|| {
                                format!("LocalId {} inexistente en AssignLocal", local.0)
                            })?
                            .ty;
                        let value_ty = &expression(function, *value)?.ty;
                        if resource_owner(local_ty) || resource_owner(value_ty) {
                            instructions.push(ResourceInstruction::AssignOwner {
                                local: *local,
                                value: *value,
                                replaces_owner: true,
                            });
                        } else {
                            if local_ty != value_ty {
                                return Err(format!(
                                    "AssignLocal de LocalId {} tiene tipos incompatibles: {:?} <- {:?}",
                                    local.0, local_ty, value_ty
                                ));
                            }
                            instructions.push(ResourceInstruction::AssignLocal {
                                local: *local,
                                value: *value,
                            });
                        }
                    }
                    OwnershipOperation::BindPattern { source, local } => {
                        instructions.push(ResourceInstruction::BindPattern {
                            source: source.clone(),
                            local: *local,
                        });
                    }
                    OwnershipOperation::AssignPlace { target, value } => {
                        let target_expression = expression(function, *target)?;
                        if let FrontendExpressionKind::Index { base, index } =
                            &target_expression.kind
                        {
                            let base_expression = expression(function, *base)?;
                            if let Type::Vega { head, args, .. } = &base_expression.ty {
                                if head == "Map" && args.len() == 2 {
                                    let key_expression = expression(function, *index)?;
                                    let value_expression = expression(function, *value)?;
                                    if key_expression.ty != args[0]
                                        || value_expression.ty != args[1]
                                    {
                                        return Err(format!(
                                            "asignación Map indexada incompatible en ValueId {}: clave {:?}, valor {:?}, esperado {:?}/{:?}",
                                            target.0, key_expression.ty, value_expression.ty, args[0], args[1]
                                        ));
                                    }
                                    emit_value(
                                        function,
                                        function_index,
                                        &owner_model,
                                        *target,
                                        &mut emitted,
                                        &mut instructions,
                                    )?;
                                    emit_value(
                                        function,
                                        function_index,
                                        &owner_model,
                                        *value,
                                        &mut emitted,
                                        &mut instructions,
                                    )?;
                                    instructions.push(ResourceInstruction::MapInsert {
                                        container: *base,
                                        key: *index,
                                        value: *value,
                                        key_id: mutation_element_id(
                                            *base,
                                            *target,
                                            ElementRole::MapKey,
                                        ),
                                        value_id: mutation_element_id(
                                            *base,
                                            *target,
                                            ElementRole::MapValue,
                                        ),
                                    });
                                    continue;
                                }
                            }
                        }
                        emit_value(
                            function,
                            function_index,
                            &owner_model,
                            *target,
                            &mut emitted,
                            &mut instructions,
                        )?;
                        emit_value(
                            function,
                            function_index,
                            &owner_model,
                            *value,
                            &mut emitted,
                            &mut instructions,
                        )?;
                        instructions.push(ResourceInstruction::AssignPlace {
                            target: *target,
                            value: *value,
                        });
                    }
                    OwnershipOperation::Invoke { call } => {
                        emit_value(
                            function,
                            function_index,
                            &owner_model,
                            *call,
                            &mut emitted,
                            &mut instructions,
                        )?;
                        instructions.push(ResourceInstruction::Invoke { call: *call });
                    }
                    OwnershipOperation::Evaluate(value) => {
                        emit_value(
                            function,
                            function_index,
                            &owner_model,
                            *value,
                            &mut emitted,
                            &mut instructions,
                        )?;
                        instructions.push(ResourceInstruction::Evaluate(*value));
                    }
                },
            }
        }
        match &block.terminator {
            crate::ownership_cfg::OwnershipTerminator::Branch { condition, .. } => {
                emit_value(
                    function,
                    function_index,
                    &owner_model,
                    *condition,
                    &mut emitted,
                    &mut instructions,
                )?;
            }
            crate::ownership_cfg::OwnershipTerminator::Match { scrutinee, .. } => {
                emit_value(
                    function,
                    function_index,
                    &owner_model,
                    *scrutinee,
                    &mut emitted,
                    &mut instructions,
                )?;
            }
            crate::ownership_cfg::OwnershipTerminator::ForNext { iterable, .. } => {
                emit_value(
                    function,
                    function_index,
                    &owner_model,
                    *iterable,
                    &mut emitted,
                    &mut instructions,
                )?;
            }
            crate::ownership_cfg::OwnershipTerminator::Try { operand, .. }
            | crate::ownership_cfg::OwnershipTerminator::Propagate { operand, .. } => {
                emit_value(
                    function,
                    function_index,
                    &owner_model,
                    *operand,
                    &mut emitted,
                    &mut instructions,
                )?;
            }
            crate::ownership_cfg::OwnershipTerminator::Return(Some(value))
                if expression(function, *value)?.ty.is_resource() =>
            {
                emit_value(
                    function,
                    function_index,
                    &owner_model,
                    *value,
                    &mut emitted,
                    &mut instructions,
                )?;
            }
            _ => {}
        }
        blocks.push(ResourceBlock {
            id: block.id,
            instructions,
            terminator: block.terminator.clone(),
        });
    }
    Ok(ResourceSsaFunction {
        name: function.name.clone(),
        params: function.params.clone(),
        generic_params: function.generic_params.clone(),
        generic_bounds: function.generic_bounds.clone(),
        attributes: function.attributes.clone(),
        is_async: function.is_async,
        return_type: function.return_type.clone(),
        return_origin: function.return_origin.clone(),
        owner_model,
        locals: function
            .locals
            .iter()
            .map(|local| (local.id, local.ty.clone(), local.parameter))
            .collect(),
        values: function
            .expressions
            .iter()
            .map(ResourceValue::from_frontend)
            .collect(),
        temporary_values: function.temporary_values.clone(),
        blocks,
        entry: function.ownership_cfg.entry,
    })
}

pub fn lower(module: &FrontendModule) -> Result<ResourceSsaModule, Vec<ResourceIrError>> {
    let mut functions = Vec::with_capacity(module.functions.len());
    let mut errors = Vec::new();
    for (index, function) in module.functions.iter().enumerate() {
        match lower_function(function, index, &module.layouts, &module.external_calls) {
            Ok(lowered) => functions.push(lowered),
            Err(message) => errors.push(ResourceIrError {
                function: function.name.clone(),
                message,
            }),
        }
    }
    if errors.is_empty() {
        Ok(ResourceSsaModule {
            functions,
            metadata: module_metadata(module),
        })
    } else {
        Err(errors)
    }
}

pub fn verify(module: &ResourceSsaModule) -> Result<(), Vec<ResourceIrError>> {
    let mut errors = Vec::new();
    let mut names = BTreeSet::new();
    let mut metadata_names = BTreeSet::new();
    for declaration in &module.metadata.declarations {
        if declaration.name.trim().is_empty()
            || !metadata_names.insert((declaration.kind, declaration.name.clone()))
        {
            errors.push(ResourceIrError {
                function: "<módulo>".into(),
                message: "declaración Resource vacía o duplicada".into(),
            });
        }
    }
    if module
        .metadata
        .external_calls
        .iter()
        .any(|name| name.trim().is_empty())
        || module
            .metadata
            .external_calls
            .iter()
            .collect::<BTreeSet<_>>()
            .len()
            != module.metadata.external_calls.len()
    {
        errors.push(ResourceIrError {
            function: "<módulo>".into(),
            message: "external calls Resource vacías o duplicadas".into(),
        });
    }
    if let Err(layout_errors) =
        crate::drop_glue::verify_resource_type_layouts(&module.metadata.layouts)
    {
        errors.extend(layout_errors.into_iter().map(|message| ResourceIrError {
            function: "<módulo>".into(),
            message: format!("layout Resource inválido: {message}"),
        }));
    }
    for (function_index, function) in module.functions.iter().enumerate() {
        if !names.insert(function.name.clone()) {
            errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "función duplicada en Resource SSA".into(),
            });
        }
        let local_count = function.locals.len();
        let parameter_facts = function
            .params
            .iter()
            .filter_map(|parameter| {
                function
                    .locals
                    .get(parameter.local.0 as usize)
                    .map(|(_, ty, _)| (parameter.local, parameter.mode, ty.clone()))
            })
            .collect::<Vec<_>>();
        if function.owner_model.name != function.name
            || function.owner_model.function_index as usize != function_index
            || function.owner_model.return_type != function.return_type
            || function.owner_model.parameters != parameter_facts
            || function.owner_model.temporary_values != function.temporary_values
        {
            errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "firma Resource SSA no coincide con su modelo Owner autocontenido".into(),
            });
        }
        for (index, value) in function.values.iter().enumerate() {
            let mut invalid = value.id.0 as usize != index;
            let child_exists = |child: ValueId| {
                function
                    .values
                    .get(child.0 as usize)
                    .is_some_and(|candidate| candidate.id == child)
            };
            let valid_kind = match &value.kind {
                ResourceValueOperation::Bool(_) => value.ty == Type::Bool,
                ResourceValueOperation::I64(_) => value.ty == Type::I64,
                ResourceValueOperation::F64Bits(_) => value.ty == Type::F64,
                ResourceValueOperation::String(_) => value.ty == Type::String,
                ResourceValueOperation::Local(local) => function
                    .locals
                    .get(local.0 as usize)
                    .is_some_and(|(id, ty, _)| id == local && ty == &value.ty),
                ResourceValueOperation::Symbol(_) => true,
                ResourceValueOperation::Unary { operand, .. }
                | ResourceValueOperation::Try(operand)
                | ResourceValueOperation::Await(operand) => child_exists(*operand),
                ResourceValueOperation::Binary { left, right, .. } => {
                    child_exists(*left) && child_exists(*right)
                }
                ResourceValueOperation::Call {
                    callee,
                    arguments,
                    argument_modes,
                    expected_argument_types,
                    ..
                } => {
                    let receiver_exists = match callee {
                        ResourceCallable::Method { receiver, .. } => child_exists(*receiver),
                        ResourceCallable::Value(callee) => child_exists(*callee),
                        ResourceCallable::Named(_) => true,
                    };
                    receiver_exists
                        && arguments.iter().all(|argument| child_exists(*argument))
                        && arguments.len() == argument_modes.len()
                        && arguments.len() == expected_argument_types.len()
                        && arguments
                            .iter()
                            .zip(argument_modes.iter().zip(expected_argument_types))
                            .all(|(argument, (mode, expected))| {
                                (*mode == ParamMode::Read && *expected == Type::AnyRead)
                                    || function.values[argument.0 as usize].ty == *expected
                            })
                }
                ResourceValueOperation::Field { base, .. } => child_exists(*base),
                ResourceValueOperation::Index { base, index } => {
                    child_exists(*base) && child_exists(*index)
                }
                ResourceValueOperation::Lambda { body, .. } => child_exists(*body),
                ResourceValueOperation::List(items) => items.iter().all(|item| child_exists(*item)),
                ResourceValueOperation::Map(entries) => entries
                    .iter()
                    .all(|(key, value)| child_exists(*key) && child_exists(*value)),
            };
            invalid |= !valid_kind;
            if invalid {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: format!(
                        "Resource ValueId {} tiene tipo, identidad o referencias inconsistentes: {:?} {:?}",
                        value.id.0, value.ty, value.kind
                    ),
                });
            }
        }
        let expression_types = function
            .values
            .iter()
            .map(|value| (value.id, &value.ty))
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut allocation_ids = BTreeSet::new();
        let mut dynamic_ids = BTreeSet::new();
        let mut value_ids = BTreeSet::new();
        for (block_index, block) in function.blocks.iter().enumerate() {
            if block.id as usize != block_index {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "bloques Resource SSA fuera de orden".into(),
                });
            }
            for instruction in &block.instructions {
                if !instruction.is_resource_operation() {
                    errors.push(ResourceIrError {
                        function: function.name.clone(),
                        message: "instrucción no Resource dentro del CFG Resource SSA".into(),
                    });
                    continue;
                }
                match instruction {
                    ResourceInstruction::ListRead {
                        call,
                        container,
                        operation,
                        arguments,
                        signature,
                    } => {
                        let signature_matches = expression_types
                            .get(container)
                            .is_some_and(|ty| *ty == &signature.container_type)
                            && expression_types
                                .get(call)
                                .is_some_and(|ty| *ty == &signature.result_type)
                            && arguments.len() == signature.argument_types.len()
                            && arguments.iter().zip(&signature.argument_types).all(
                                |(argument, ty)| {
                                    expression_types
                                        .get(argument)
                                        .is_some_and(|actual| *actual == ty)
                                },
                            );
                        let operation_matches = matches!(operation, ListReadOperation::Get)
                            && matches!(&signature.container_type, Type::Vega { head, args, .. }
                                if head == "List" && args.as_slice() == [Type::I64])
                            && signature.argument_types.as_slice() == [Type::I64]
                            && matches!(&signature.result_type, Type::Vega { head, args, .. }
                                if head == "Option" && args.as_slice() == [Type::I64]);
                        if !signature_matches || !operation_matches {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: format!(
                                    "ListRead {:?} no conserva tipos de argumentos/receptor/retorno verificados",
                                    operation
                                ),
                            });
                        }
                    }
                    ResourceInstruction::Allocate {
                        allocation,
                        value,
                        owner_slot,
                        kind,
                        ..
                    } => {
                        if !allocation_ids.insert(*allocation) || !value_ids.insert(*value) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "allocation o ValueId duplicado".into(),
                            });
                        }
                        if owner_slot.is_some_and(|slot| slot.0 as usize >= local_count) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "slot propietario inexistente".into(),
                            });
                        }
                        if let Err(message) =
                            verify_container_owner(function, *value, *owner_slot, *kind)
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message,
                            });
                        }
                    }
                    ResourceInstruction::ConstructResult {
                        value,
                        variant,
                        payload,
                        owner_slot,
                    } => {
                        if !value_ids.insert(*value)
                            || value == payload
                            || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count)
                            || !matches!(variant.as_str(), "Ok" | "Err")
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "ConstructResult contiene discriminante, ValueId o slot inválido".into(),
                            });
                        }
                        let binding = function
                            .owner_model
                            .value_bindings
                            .iter()
                            .find(|binding| binding.value == *value);
                        if !binding.is_some_and(|binding| {
                            matches!(
                                &binding.ty,
                                Type::Vega {
                                    head,
                                    ownership: crate::verified_ir::ValueOwnership::Owned,
                                    args,
                                } if head == "Result" && args.len() == 2
                            ) && binding.owner.is_some()
                        }) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: format!(
                                    "ConstructResult {} no conserva el OwnerId tipado de ValueId {}",
                                    variant, value.0
                                ),
                            });
                        }
                    }
                    ResourceInstruction::ConstructStruct {
                        value,
                        name,
                        arguments,
                        owner_slot,
                    } => {
                        if !value_ids.insert(*value)
                            || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count)
                            || arguments.iter().any(|argument| {
                                argument == value || !expression_types.contains_key(argument)
                            })
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "ConstructStruct contiene ValueId o slot inválido".into(),
                            });
                        }
                        let binding = function
                            .owner_model
                            .value_bindings
                            .iter()
                            .find(|binding| binding.value == *value);
                        if !binding.is_some_and(|binding| {
                            matches!(
                                &binding.ty,
                                Type::Vega {
                                    head,
                                    ownership: crate::verified_ir::ValueOwnership::Owned,
                                    ..
                                } if head == name
                            ) && binding.owner.is_some()
                        }) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: format!(
                                    "ConstructStruct '{}' no conserva el OwnerId tipado de ValueId {}",
                                    name, value.0
                                ),
                            });
                        }
                        let layout = module
                            .metadata
                            .layouts
                            .iter()
                            .find(|layout| layout.name == *name);
                        let fields_match = layout
                            .and_then(|layout| {
                                binding.and_then(|binding| {
                                    concrete_struct_field_types(layout, &binding.ty)
                                })
                            })
                            .is_some_and(|fields| {
                                fields.len() == arguments.len()
                                    && fields.iter().zip(arguments).all(|(field, argument)| {
                                        expression_types
                                            .get(argument)
                                            .and_then(|ty| {
                                                crate::drop_glue::layout_type_from_ir_type(ty).ok()
                                            })
                                            .is_some_and(|actual| actual == *field)
                                    })
                            });
                        if !fields_match {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: format!(
                                    "ConstructStruct '{}' no coincide con el layout concreto y los tipos de sus campos",
                                    name
                                ),
                            });
                        }
                    }
                    ResourceInstruction::AllocateString {
                        allocation,
                        value,
                        owner_slot,
                        owner,
                        bytes,
                        byte_len,
                        capacity,
                    } => {
                        if !allocation_ids.insert(*allocation) || !value_ids.insert(*value) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "allocation o ValueId duplicado".into(),
                            });
                        }
                        if usize::try_from(*byte_len).ok() != Some(bytes.len())
                            || usize::try_from(*capacity)
                                .ok()
                                .is_none_or(|capacity| capacity < bytes.len())
                            || std::str::from_utf8(bytes).is_err()
                        {
                            errors.push(ResourceIrError { function: function.name.clone(), message: "payload String no conserva una secuencia UTF-8 válida con longitud exacta".into() });
                        }
                        if owner_slot.is_some_and(|slot| slot.0 as usize >= local_count) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "slot String inexistente".into(),
                            });
                        }
                        if let Err(message) = verify_string_owner(function, *value, *owner_slot) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message,
                            });
                        }
                        if function
                            .owner_model
                            .value_bindings
                            .iter()
                            .find(|binding| binding.value == *value)
                            .and_then(|binding| binding.owner)
                            != Some(*owner)
                        {
                            errors.push(ResourceIrError { function: function.name.clone(), message: format!(
                                "String ValueId {} no conserva el OwnerId asociado a su asignación", value.0
                            )});
                        }
                    }
                    ResourceInstruction::ListInsert { container, id, .. } => {
                        if id.container != *container
                            || id.role != ElementRole::ListValue
                            || !dynamic_ids.insert(*id)
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "ID dinámico List inválido o duplicado".into(),
                            });
                        }
                    }
                    ResourceInstruction::ListClone {
                        call,
                        source,
                        owner_slot,
                    } => {
                        if call == source
                            || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count)
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "ListClone contiene ValueId o slot inválido".into(),
                            });
                        }
                        if let Err(message) = verify_container_owner(
                            function,
                            *call,
                            *owner_slot,
                            ContainerKind::List,
                        ) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message,
                            });
                        }
                        if !function
                            .owner_model
                            .value_bindings
                            .iter()
                            .find(|binding| binding.value == *source)
                            .is_some_and(|binding| {
                                type_head(&binding.ty) == Some("List")
                                    && resource_owner(&binding.ty)
                            })
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "ListClone requiere una fuente List propietaria".into(),
                            });
                        }
                    }
                    ResourceInstruction::MapClone {
                        call,
                        source,
                        owner_slot,
                    } => {
                        if call == source
                            || owner_slot.is_some_and(|slot| slot.0 as usize >= local_count)
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "MapClone contiene ValueId o slot inválido".into(),
                            });
                        }
                        if let Err(message) =
                            verify_container_owner(function, *call, *owner_slot, ContainerKind::Map)
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message,
                            });
                        }
                        if !function
                            .owner_model
                            .value_bindings
                            .iter()
                            .find(|binding| binding.value == *source)
                            .is_some_and(|binding| {
                                type_head(&binding.ty) == Some("Map") && resource_owner(&binding.ty)
                            })
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "MapClone requiere una fuente Map propietaria".into(),
                            });
                        }
                    }
                    ResourceInstruction::MapInsert {
                        container,
                        key_id,
                        value_id,
                        ..
                    } => {
                        if key_id.container != *container
                            || value_id.container != *container
                            || key_id.role != ElementRole::MapKey
                            || value_id.role != ElementRole::MapValue
                            || key_id.ordinal != value_id.ordinal
                            || !dynamic_ids.insert(*key_id)
                            || !dynamic_ids.insert(*value_id)
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "IDs dinámicos Map inválidos o duplicados".into(),
                            });
                        }
                    }
                    ResourceInstruction::MapRead {
                        call,
                        container,
                        arguments,
                        ..
                    } => {
                        let container_is_map = expression_types.get(container).is_some_and(|ty| {
                            matches!(
                                ty,
                                Type::Vega {
                                    head,
                                    ownership: crate::verified_ir::ValueOwnership::Owned,
                                    ..
                                } if head == "Map"
                            )
                        });
                        if !expression_types.contains_key(call)
                            || !expression_types.contains_key(container)
                            || arguments
                                .iter()
                                .any(|argument| !expression_types.contains_key(argument))
                            || !container_is_map
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "MapRead referencia ValueId inexistente o un contenedor que no es Map propietario".into(),
                            });
                        }
                    }
                    ResourceInstruction::ListMutate {
                        container,
                        inserted_id,
                        ..
                    } => {
                        if inserted_id.is_some_and(|id| {
                            id.container != *container
                                || id.role != ElementRole::ListValue
                                || !dynamic_ids.insert(id)
                        }) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "ID de inserción List inválido o duplicado".into(),
                            });
                        }
                    }
                    ResourceInstruction::MapMutate {
                        container,
                        inserted_key_id,
                        inserted_value_id,
                        ..
                    } => match (inserted_key_id, inserted_value_id) {
                        (Some(key), Some(value))
                            if key.container == *container
                                && value.container == *container
                                && key.ordinal == value.ordinal
                                && key.role == ElementRole::MapKey
                                && value.role == ElementRole::MapValue
                                && dynamic_ids.insert(*key)
                                && dynamic_ids.insert(*value) => {}
                        (None, None) => {}
                        _ => errors.push(ResourceIrError {
                            function: function.name.clone(),
                            message: "par de IDs dinámicos Map inválido".into(),
                        }),
                    },
                    ResourceInstruction::InitializeOwner { place }
                    | ResourceInstruction::ReadOwner { place }
                    | ResourceInstruction::MoveOwner { place }
                    | ResourceInstruction::BorrowOwner { place, .. }
                    | ResourceInstruction::DropOwner { place, .. }
                    | ResourceInstruction::AssumeVariant { place, .. } => {
                        if place.local.0 as usize >= local_count {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "operación de ownership referencia un local inexistente"
                                    .into(),
                            });
                        }
                    }
                    ResourceInstruction::BindPattern { source, local } => {
                        if source.local.0 as usize >= local_count || local.0 as usize >= local_count
                        {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "binding de patrón referencia un local inexistente".into(),
                            });
                        }
                    }
                    ResourceInstruction::AssignOwner { local, .. }
                        if local.0 as usize >= local_count =>
                    {
                        errors.push(ResourceIrError {
                            function: function.name.clone(),
                            message: "asignación referencia un local inexistente".into(),
                        });
                    }
                    ResourceInstruction::AssignLocal { local, .. } => {
                        if local.0 as usize >= local_count {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "AssignLocal referencia un local inexistente".into(),
                            });
                        } else if resource_owner(&function.locals[local.0 as usize].1) {
                            errors.push(ResourceIrError {
                                function: function.name.clone(),
                                message: "AssignLocal no puede escribir un slot propietario; requiere AssignOwner".into(),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        if function.entry as usize >= function.blocks.len() && !function.blocks.is_empty() {
            errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "bloque de entrada Resource SSA inexistente".into(),
            });
        }
    }
    if let Err(owner_errors) = crate::owner_model::verify_module(
        &module
            .functions
            .iter()
            .map(|function| function.owner_model.clone())
            .collect::<Vec<_>>(),
    ) {
        for error in owner_errors {
            errors.push(ResourceIrError {
                function: error.function,
                message: format!("modelo de propietarios inválido: {}", error.message),
            });
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub fn lower_and_verify(
    module: &FrontendModule,
) -> Result<ResourceSsaModule, Vec<ResourceIrError>> {
    let lowered = lower(module)?;
    verify(&lowered)?;
    Ok(lowered)
}

/// Lower every verified Resource SSA operation into explicit low-level IR
/// instructions while preserving the Resource SSA block/value/owner/allocation
/// identities and terminators. This transformation is deterministic; the
/// module verifier rebuilds it and compares the complete result.
pub fn lower_to_low_level(
    module: &ResourceSsaModule,
) -> crate::verified_ir::ResourceLowLevelModule {
    use crate::verified_ir::{
        Instruction, ResourceLowLevelBlock, ResourceLowLevelFunction, ResourceLowLevelModule,
    };

    ResourceLowLevelModule {
        metadata: module.metadata.clone(),
        functions: module
            .functions
            .iter()
            .map(|function| ResourceLowLevelFunction {
                name: function.name.clone(),
                params: function.params.clone(),
                generic_params: function.generic_params.clone(),
                generic_bounds: function.generic_bounds.clone(),
                attributes: function.attributes.clone(),
                is_async: function.is_async,
                return_type: function.return_type.clone(),
                return_origin: function.return_origin.clone(),
                owner_model: function.owner_model.clone(),
                locals: function.locals.clone(),
                values: function.values.clone(),
                temporary_values: function.temporary_values.clone(),
                entry: crate::verified_ir::BlockId(function.entry),
                blocks: function
                    .blocks
                    .iter()
                    .map(|block| ResourceLowLevelBlock {
                        id: crate::verified_ir::BlockId(block.id),
                        instructions: block
                            .instructions
                            .iter()
                            .cloned()
                            .map(|operation| Instruction {
                                result: None,
                                kind: operation,
                            })
                            .collect(),
                        terminator: block.terminator.clone(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Reconstructs the resource operation stream from the verified low-level
/// resource CFG. Used by emitters so the checked low-level form is their
/// operation source; any non-resource instruction is rejected.
pub fn from_low_level(
    module: &crate::verified_ir::ResourceLowLevelModule,
) -> Result<ResourceSsaModule, String> {
    module
        .functions
        .iter()
        .map(|function| {
            let blocks = function
                .blocks
                .iter()
                .map(|block| {
                    let instructions = block
                        .instructions
                        .iter()
                        .map(|instruction| match &instruction.kind {
                            operation
                                if operation.is_resource_operation()
                                    && instruction.result.is_none() =>
                            {
                                Ok(operation.clone())
                            }
                            _ => Err(format!(
                                "{}: instrucción no Resource en CFG de recursos",
                                function.name
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(ResourceBlock {
                        id: block.id.0,
                        instructions,
                        terminator: block.terminator.clone(),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(ResourceSsaFunction {
                name: function.name.clone(),
                params: function.params.clone(),
                generic_params: function.generic_params.clone(),
                generic_bounds: function.generic_bounds.clone(),
                attributes: function.attributes.clone(),
                is_async: function.is_async,
                return_type: function.return_type.clone(),
                return_origin: function.return_origin.clone(),
                owner_model: function.owner_model.clone(),
                locals: function.locals.clone(),
                values: function.values.clone(),
                temporary_values: function.temporary_values.clone(),
                blocks,
                entry: function.entry.0,
            })
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|functions| ResourceSsaModule {
            functions,
            metadata: module.metadata.clone(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_allocation_requires_a_canonical_owner_identity() {
        let value = ValueId(3);
        let owner = crate::owner_model::OwnerId {
            function: 0,
            index: 0,
            kind: crate::owner_model::OwnerIdentityKind::SsaValue,
        };
        let location = crate::owner_model::OwnerLocation::Temporary(value);
        let mut function = ResourceSsaFunction {
            name: "main".into(),
            params: Vec::new(),
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            owner_model: crate::owner_model::OwnerFunction {
                name: "main".into(),
                function_index: 0,
                return_type: Type::Unit,
                parameters: Vec::new(),
                temporary_values: Vec::new(),
                value_bindings: vec![crate::owner_model::OwnerValueBinding {
                    value,
                    ty: Type::Resource("List".into()),
                    location: location.clone(),
                    owner: Some(owner),
                }],
                definitions: vec![crate::owner_model::OwnerDefinition {
                    id: owner,
                    ty: Type::Resource("List".into()),
                    origin: crate::owner_model::OwnerOrigin::SsaValue { value },
                    location,
                }],
                tracked_locations: Vec::new(),
                tracked_loans: Vec::new(),
                external_calls: Vec::new(),
                blocks: Vec::new(),
                entry: 0,
            },
            locals: Vec::new(),
            values: Vec::new(),
            temporary_values: Vec::new(),
            blocks: Vec::new(),
            entry: 0,
        };

        assert!(verify_container_owner(&function, value, None, ContainerKind::List).is_ok());
        assert!(verify_container_owner(&function, value, None, ContainerKind::Map).is_err());

        function.owner_model.value_bindings[0].owner = None;
        assert!(verify_container_owner(&function, value, None, ContainerKind::List).is_err());
    }

    #[test]
    fn string_allocation_requires_its_canonical_owner_identity() {
        let value = ValueId(4);
        let owner = crate::owner_model::OwnerId {
            function: 0,
            index: 0,
            kind: crate::owner_model::OwnerIdentityKind::SsaValue,
        };
        let location = crate::owner_model::OwnerLocation::Temporary(value);
        let function = ResourceSsaFunction {
            name: "main".into(),
            params: Vec::new(),
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            owner_model: crate::owner_model::OwnerFunction {
                name: "main".into(),
                function_index: 0,
                return_type: Type::Unit,
                parameters: Vec::new(),
                temporary_values: Vec::new(),
                value_bindings: vec![crate::owner_model::OwnerValueBinding {
                    value,
                    ty: Type::String,
                    location: location.clone(),
                    owner: Some(owner),
                }],
                definitions: vec![crate::owner_model::OwnerDefinition {
                    id: owner,
                    ty: Type::String,
                    origin: crate::owner_model::OwnerOrigin::SsaValue { value },
                    location,
                }],
                tracked_locations: Vec::new(),
                tracked_loans: Vec::new(),
                external_calls: Vec::new(),
                blocks: Vec::new(),
                entry: 0,
            },
            locals: Vec::new(),
            values: Vec::new(),
            temporary_values: Vec::new(),
            blocks: Vec::new(),
            entry: 0,
        };
        assert!(verify_string_owner(&function, value, None).is_ok());
    }

    #[test]
    fn string_allocation_rejects_missing_or_mismatched_owner_identity() {
        let value = ValueId(4);
        let mut function = ResourceSsaFunction {
            name: "main".into(),
            params: Vec::new(),
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            owner_model: crate::owner_model::OwnerFunction {
                name: "main".into(),
                function_index: 0,
                return_type: Type::Unit,
                parameters: Vec::new(),
                temporary_values: Vec::new(),
                value_bindings: Vec::new(),
                definitions: Vec::new(),
                tracked_locations: Vec::new(),
                tracked_loans: Vec::new(),
                external_calls: Vec::new(),
                blocks: Vec::new(),
                entry: 0,
            },
            locals: Vec::new(),
            values: Vec::new(),
            temporary_values: Vec::new(),
            blocks: Vec::new(),
            entry: 0,
        };
        assert!(verify_string_owner(&function, value, None).is_err());
        function
            .owner_model
            .value_bindings
            .push(crate::owner_model::OwnerValueBinding {
                value,
                ty: Type::String,
                location: crate::owner_model::OwnerLocation::Temporary(value),
                owner: None,
            });
        assert!(verify_string_owner(&function, value, None).is_err());
    }

    #[test]
    fn string_payload_preserves_empty_and_multibyte_utf8_bytes() {
        let (empty, empty_len) = string_payload("").unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty_len, 0);

        let source = "Vega — ñ 🦀";
        let (bytes, byte_len) = string_payload(source).unwrap();
        assert_eq!(bytes, source.as_bytes());
        assert_eq!(byte_len as usize, source.len());
        assert_ne!(byte_len as usize, source.chars().count());
    }

    #[test]
    fn dynamic_element_ids_distinguish_map_key_and_value() {
        let container = ValueId(7);
        let key = DynamicElementId {
            container,
            ordinal: 0,
            role: ElementRole::MapKey,
        };
        let value = DynamicElementId {
            container,
            ordinal: 0,
            role: ElementRole::MapValue,
        };
        assert_ne!(key, value);
        assert_eq!(key.container, value.container);
        assert_eq!(key.ordinal, value.ordinal);
    }

    #[test]
    fn allocation_ids_are_stable_for_function_and_value_pair() {
        assert_eq!(allocation_id(2, ValueId(9)), allocation_id(2, ValueId(9)));
        assert_ne!(allocation_id(2, ValueId(9)), allocation_id(3, ValueId(9)));
    }

    #[test]
    fn dynamic_mutation_ids_are_unique_per_insert_call() {
        let container = ValueId(7);
        let first = mutation_element_id(container, ValueId(20), ElementRole::ListValue);
        let second = mutation_element_id(container, ValueId(21), ElementRole::ListValue);
        assert_ne!(first, second);

        let key = mutation_element_id(container, ValueId(22), ElementRole::MapKey);
        let value = mutation_element_id(container, ValueId(22), ElementRole::MapValue);
        assert_ne!(key, value);
        assert_eq!(key.ordinal, value.ordinal);
        assert_eq!(key.container, value.container);
    }
}
