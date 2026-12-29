//! Explicit owner identities and ownership-boundary model for Resource SSA.
//!
//! LocalId is a storage slot, not an owner identity. This module assigns stable
//! symbolic identities to owned SSA values and parameters, then records every
//! bind, replacement, call transfer, return, field store, wrapper store,
//! borrow and destruction in the same CFG as Resource SSA.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ownership_cfg::{
    LoanId, OwnershipEvent, OwnershipInstruction, OwnershipOperation, OwnershipTerminator,
    PlacePath, Projection,
};
mod identity;
use self::identity::OwnerIdentityRegistry;

use crate::verified_ir::{
    FrontendCallable, FrontendExpressionKind, FrontendFunction, FrontendModule, FrontendTypeLayout,
    FrontendTypeLayoutKind, LayoutType, LocalId, ParamMode, Type, ValueId, ValueOwnership,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OwnerId {
    pub function: u32,
    pub index: u32,
    pub kind: OwnerIdentityKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OwnerIdentityKind {
    Parameter,
    SsaValue,
    Projection,
    Phi,
    LocalStorage,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OwnerLocation {
    Local(LocalId),
    Temporary(ValueId),
    Field {
        base: Box<OwnerLocation>,
        name: String,
    },
    VariantField {
        base: Box<OwnerLocation>,
        variant: String,
        index: u32,
    },
    GenericPayload {
        base: Box<OwnerLocation>,
        index: u32,
    },
    DynamicPayload {
        base: Box<OwnerLocation>,
        operation: ValueId,
        index: u32,
    },
    DynamicIndex {
        base: Box<OwnerLocation>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerState {
    Uninitialized,
    Valid,
    Moved,
    PartiallyMoved,
    BorrowedShared,
    BorrowedMutable,
    Destroyed,
    InTransit,
    Transferred,
    Returned,
    MaybeValid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerDefinition {
    pub id: OwnerId,
    pub ty: Type,
    pub origin: OwnerOrigin,
    pub location: OwnerLocation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerValueBinding {
    pub value: ValueId,
    pub ty: Type,
    pub location: OwnerLocation,
    /// None means the SSA expression aliases the owner currently stored at this location.
    pub owner: Option<OwnerId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnerOrigin {
    OwnParameter {
        local: LocalId,
    },
    SsaValue {
        value: ValueId,
    },
    Field {
        value: ValueId,
        parent: ValueId,
        name: String,
    },
    VariantPayload {
        parent: ValueId,
        variant: String,
        index: u32,
    },
    GenericPayload {
        parent: ValueId,
        index: u32,
    },
    LocalStorage {
        local: LocalId,
        site: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnerAction {
    Init {
        place: PlacePath,
        owner: OwnerId,
    },
    AcquireParameter {
        owner: OwnerId,
        local: LocalId,
    },
    Materialize {
        owner: OwnerId,
        value: ValueId,
        location: OwnerLocation,
    },
    Read {
        place: PlacePath,
    },
    Move {
        place: PlacePath,
    },
    Borrow {
        place: PlacePath,
        loan: LoanId,
        mutable: bool,
    },
    AssumeVariant {
        place: PlacePath,
        variant: String,
        payloads: Vec<(u32, Type)>,
    },
    EndBorrow {
        loan: LoanId,
        conditional: bool,
    },
    Drop {
        place: PlacePath,
        conditional: bool,
    },
    DropLocation {
        location: OwnerLocation,
        conditional: bool,
    },
    Bind {
        source: OwnerLocation,
        destination: OwnerLocation,
    },
    Replace {
        source: OwnerLocation,
        destination: OwnerLocation,
    },
    TransferCall {
        source: OwnerLocation,
        call: ValueId,
        callee: String,
        parameter_index: Option<u32>,
        argument_type: Type,
    },
    Return {
        source: OwnerLocation,
        value: ValueId,
    },
    Propagate {
        source: OwnerLocation,
        operand: ValueId,
    },
    UnwrapTry {
        source: OwnerLocation,
        result: OwnerLocation,
        payload_type: Type,
    },
    StoreField {
        source: OwnerLocation,
        destination: OwnerLocation,
    },
    Wrap {
        source: OwnerLocation,
        wrapper: ValueId,
        variant: String,
        field_index: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerBlock {
    pub id: u32,
    pub actions: Vec<OwnerAction>,
    pub terminator: OwnershipTerminator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerFunction {
    pub name: String,
    pub function_index: u32,
    pub return_type: Type,
    pub parameters: Vec<(LocalId, ParamMode, Type)>,
    pub temporary_values: Vec<(ValueId, LocalId)>,
    pub value_bindings: Vec<OwnerValueBinding>,
    pub definitions: Vec<OwnerDefinition>,
    pub tracked_locations: Vec<OwnerLocation>,
    pub tracked_loans: Vec<LoanId>,
    pub external_calls: Vec<String>,
    pub blocks: Vec<OwnerBlock>,
    pub entry: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnerModule {
    pub functions: Vec<OwnerFunction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerModelError {
    pub function: String,
    pub block: Option<u32>,
    pub message: String,
}

fn expr(
    function: &FrontendFunction,
    id: ValueId,
) -> Result<&crate::verified_ir::FrontendExpression, String> {
    function
        .expressions
        .get(id.0 as usize)
        .filter(|item| item.id == id)
        .ok_or_else(|| format!("ValueId {} inexistente en modelo de propietarios", id.0))
}

fn location_for_value(function: &FrontendFunction, id: ValueId) -> Result<OwnerLocation, String> {
    let item = expr(function, id)?;
    match &item.kind {
        FrontendExpressionKind::Local(local) => Ok(OwnerLocation::Local(*local)),
        FrontendExpressionKind::Field { base, name } => Ok(OwnerLocation::Field {
            base: Box::new(location_for_value(function, *base)?),
            name: name.clone(),
        }),
        _ => {
            if let Some((_, local)) = function
                .temporary_values
                .iter()
                .find(|(value, _)| *value == id)
            {
                Ok(OwnerLocation::Local(*local))
            } else {
                Ok(OwnerLocation::Temporary(id))
            }
        }
    }
}

fn location_for_place(place: &PlacePath) -> OwnerLocation {
    let mut location = OwnerLocation::Local(place.local);
    for projection in &place.projections {
        location = match projection {
            Projection::Field(name) => OwnerLocation::Field {
                base: Box::new(location),
                name: name.clone(),
            },
            Projection::VariantField { variant, index } => OwnerLocation::VariantField {
                base: Box::new(location),
                variant: variant.clone(),
                index: *index,
            },
            Projection::DynamicIndex => OwnerLocation::DynamicIndex {
                base: Box::new(location),
            },
        };
    }
    location
}

fn location_for_consumed_value(
    function: &FrontendFunction,
    id: ValueId,
) -> Result<OwnerLocation, String> {
    // Must mirror OwnershipCfgBuilder::place_of: Local/Field remain their
    // original places; only computed expressions use temporary_values.
    location_for_value(function, id)
}

fn is_materialized_expression(function: &FrontendFunction, id: ValueId) -> bool {
    expr(function, id).is_ok_and(|item| {
        !matches!(
            item.kind,
            FrontendExpressionKind::Local(_)
                | FrontendExpressionKind::Field { .. }
                | FrontendExpressionKind::Try(_)
        )
    })
}

fn is_owned_value(function: &FrontendFunction, id: ValueId) -> bool {
    let Ok(item) = expr(function, id) else {
        return false;
    };
    if !item.ty.is_resource() {
        return false;
    }
    match &item.kind {
        FrontendExpressionKind::Local(local) => function
            .params
            .iter()
            .find(|parameter| parameter.local == *local)
            .map(|parameter| parameter.mode == ParamMode::Own)
            .unwrap_or(true),
        FrontendExpressionKind::Field { base, .. } => is_owned_value(function, *base),
        FrontendExpressionKind::Index { .. } => false,
        _ => true,
    }
}

fn owner_id(function_index: u32, index: u32, kind: OwnerIdentityKind) -> OwnerId {
    OwnerId {
        function: function_index,
        index,
        kind,
    }
}

fn checked_index(index: usize, context: &str) -> Result<u32, String> {
    u32::try_from(index).map_err(|_| format!("{context}: índice excede el espacio u32"))
}

fn checked_payload_index(
    index: usize,
    multiplier: u32,
    offset: u32,
    context: &str,
) -> Result<u32, String> {
    checked_index(index, context)?
        .checked_mul(multiplier)
        .and_then(|value| value.checked_add(offset))
        .ok_or_else(|| format!("{context}: colisión potencial por desbordamiento de índice"))
}

fn ssa_owner_index(function: &FrontendFunction, id: ValueId) -> Result<u32, String> {
    expr(function, id)?;
    let mut next = 0u32;
    for item in &function.expressions {
        if !is_owned_value(function, item.id)
            || matches!(item.kind, FrontendExpressionKind::Local(_))
        {
            continue;
        }
        if item.id == id {
            return Ok(next);
        }
        next = next
            .checked_add(1)
            .ok_or_else(|| format!("demasiados valores SSA propietarios en '{}'", function.name))?;
    }
    Err(format!(
        "ValueId {} no tiene identidad SSA propietaria",
        id.0
    ))
}

fn value_definition(
    function: &FrontendFunction,
    function_index: u32,
    id: ValueId,
) -> Result<OwnerDefinition, String> {
    let item = expr(function, id)?;
    let index = ssa_owner_index(function, id)?;
    Ok(OwnerDefinition {
        id: owner_id(function_index, index, OwnerIdentityKind::SsaValue),
        ty: item.ty.clone(),
        origin: match &item.kind {
            FrontendExpressionKind::Field { base, name } => OwnerOrigin::Field {
                value: id,
                parent: *base,
                name: name.clone(),
            },
            _ => OwnerOrigin::SsaValue { value: id },
        },
        location: location_for_value(function, id)?,
    })
}

fn type_head(ty: &Type) -> Option<&str> {
    match ty {
        Type::Vega { head, .. } | Type::Resource(head) => Some(head),
        _ => None,
    }
}

fn append_aggregate_payload_actions(
    function: &FrontendFunction,
    function_index: u32,
    value: ValueId,
    actions: &mut Vec<OwnerAction>,
) -> Result<(), String> {
    let base = location_for_value(function, value)?;
    match &expr(function, value)?.kind {
        FrontendExpressionKind::List(items) => {
            for (index, item) in items.iter().enumerate() {
                if is_owned_value(function, *item) {
                    if is_materialized_expression(function, *item) {
                        let definition = value_definition(function, function_index, *item)?;
                        actions.push(OwnerAction::Materialize {
                            owner: definition.id,
                            value: *item,
                            location: definition.location.clone(),
                        });
                    }
                    actions.push(OwnerAction::StoreField {
                        source: location_for_value(function, *item)?,
                        destination: OwnerLocation::GenericPayload {
                            base: Box::new(base.clone()),
                            index: checked_index(index, "elemento de lista")?,
                        },
                    });
                }
            }
        }
        FrontendExpressionKind::Map(entries) => {
            for (index, (key, item)) in entries.iter().enumerate() {
                if is_owned_value(function, *key) {
                    if is_materialized_expression(function, *key) {
                        let definition = value_definition(function, function_index, *key)?;
                        actions.push(OwnerAction::Materialize {
                            owner: definition.id,
                            value: *key,
                            location: definition.location.clone(),
                        });
                    }
                    actions.push(OwnerAction::StoreField {
                        source: location_for_value(function, *key)?,
                        destination: OwnerLocation::GenericPayload {
                            base: Box::new(base.clone()),
                            index: checked_payload_index(index, 2, 0, "clave de mapa")?,
                        },
                    });
                }
                if is_owned_value(function, *item) {
                    if is_materialized_expression(function, *item) {
                        let definition = value_definition(function, function_index, *item)?;
                        actions.push(OwnerAction::Materialize {
                            owner: definition.id,
                            value: *item,
                            location: definition.location.clone(),
                        });
                    }
                    actions.push(OwnerAction::StoreField {
                        source: location_for_value(function, *item)?,
                        destination: OwnerLocation::GenericPayload {
                            base: Box::new(base.clone()),
                            index: checked_payload_index(index, 2, 1, "valor de mapa")?,
                        },
                    });
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn callee_name(function: &FrontendFunction, callable: &FrontendCallable) -> Result<String, String> {
    match callable {
        FrontendCallable::Named(name) => Ok(name.clone()),
        FrontendCallable::Value(value) => Ok(format!("indirect#{}", value.0)),
        FrontendCallable::Method { receiver, name } => {
            let receiver_type = &expr(function, *receiver)?.ty;
            Ok(type_head(receiver_type)
                .map(|head| format!("{head}::{name}"))
                .unwrap_or_else(|| format!("method::{name}")))
        }
    }
}

fn resolve_layout_type(
    layout_type: &LayoutType,
    generic_params: &[crate::verified_ir::LayoutGenericParameter],
    generic_args: &[Type],
    layouts: &[FrontendTypeLayout],
) -> Type {
    match layout_type {
        LayoutType::Unit => Type::Unit,
        LayoutType::Bool => Type::Bool,
        LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::I64
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64 => Type::I64,
        LayoutType::F32 | LayoutType::F64 => Type::F64,
        LayoutType::Char => Type::I64,
        LayoutType::String => Type::String,
        LayoutType::View => Type::Ref {
            kind: crate::verified_ir::BorrowKind::Shared,
            pointee: Box::new(Type::Unknown("layout view".into())),
        },
        LayoutType::Parameter(name) => generic_params
            .iter()
            .position(|parameter| parameter.name == *name)
            .and_then(|index| generic_args.get(index))
            .cloned()
            .unwrap_or_else(|| Type::Unknown(format!("generic parameter {name}"))),
        LayoutType::Named { name, args } => {
            let resolved_args: Vec<_> = args
                .iter()
                .map(|argument| {
                    resolve_layout_type(argument, generic_params, generic_args, layouts)
                })
                .collect();
            let derives_copy = layouts
                .iter()
                .find(|layout| layout.name == *name)
                .is_some_and(|layout| layout.derives_copy)
                && resolved_args.iter().all(Type::is_copy);
            Type::Vega {
                head: name.clone(),
                args: resolved_args,
                ownership: if derives_copy {
                    ValueOwnership::Copy
                } else {
                    ValueOwnership::Owned
                },
            }
        }
    }
}

fn variant_payload_types(
    function: &FrontendFunction,
    layouts: &[FrontendTypeLayout],
    place: &PlacePath,
    variant: &str,
) -> Result<Vec<(u32, Type)>, String> {
    let Some(local) = function.locals.get(place.local.0 as usize) else {
        return Ok(Vec::new());
    };
    match &local.ty {
        Type::Vega { head, args, .. } if head == "Option" && variant == "Some" => {
            return Ok(args
                .first()
                .filter(|ty| ty.is_resource())
                .cloned()
                .map(|ty| vec![(0, ty)])
                .unwrap_or_default());
        }
        Type::Vega { head, args, .. } if head == "Result" => {
            let index = match variant {
                "Ok" => Some(0),
                "Err" => Some(1),
                _ => None,
            };
            return Ok(index
                .and_then(|index| {
                    args.get(index)
                        .filter(|ty| ty.is_resource())
                        .cloned()
                        .map(|ty| vec![(0, ty)])
                })
                .unwrap_or_default());
        }
        _ => {}
    }
    let (head, generic_args) = match &local.ty {
        Type::Vega { head, args, .. } => (head.as_str(), args.as_slice()),
        Type::Resource(head) => (head.as_str(), &[][..]),
        _ => return Ok(Vec::new()),
    };
    let Some(layout) = layouts.iter().find(|layout| layout.name == head) else {
        return Ok(Vec::new());
    };
    let FrontendTypeLayoutKind::Enum { variants } = &layout.kind else {
        return Ok(Vec::new());
    };
    let Some(selected) = variants.iter().find(|item| item.name == variant) else {
        return Ok(Vec::new());
    };
    selected
        .fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let index = checked_index(index, "payload de enum")?;
            let ty = resolve_layout_type(&field.ty, &layout.generic_params, generic_args, layouts);
            Ok((index, ty))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|fields| {
            fields
                .into_iter()
                .filter(|(_, ty)| ty.is_resource())
                .collect()
        })
}

fn collect_aggregate_child_locations(
    function: &FrontendFunction,
    value: ValueId,
    locations: &mut BTreeSet<OwnerLocation>,
    visited: &mut BTreeSet<ValueId>,
) -> Result<(), String> {
    if !visited.insert(value) {
        return Ok(());
    }
    match &expr(function, value)?.kind {
        FrontendExpressionKind::List(items) => {
            for item in items {
                if is_owned_value(function, *item) {
                    locations.insert(location_for_value(function, *item)?);
                }
                collect_aggregate_child_locations(function, *item, locations, visited)?;
            }
        }
        FrontendExpressionKind::Map(entries) => {
            for (key, value) in entries {
                for item in [key, value] {
                    if is_owned_value(function, *item) {
                        locations.insert(location_for_value(function, *item)?);
                    }
                    collect_aggregate_child_locations(function, *item, locations, visited)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn collect_block_deferred_transfers(
    function: &FrontendFunction,
    block: &crate::ownership_cfg::OwnershipBlock,
) -> Result<BTreeSet<OwnerLocation>, String> {
    let mut locations = BTreeSet::new();
    let mut visited = BTreeSet::new();
    match &block.terminator {
        OwnershipTerminator::Try { operand, .. }
        | OwnershipTerminator::Propagate { operand, .. } => {
            locations.insert(location_for_value(function, *operand)?);
            collect_aggregate_child_locations(function, *operand, &mut locations, &mut visited)?;
        }
        OwnershipTerminator::Return(Some(value)) => {
            if is_owned_value(function, *value) {
                locations.insert(location_for_value(function, *value)?);
            }
            collect_aggregate_child_locations(function, *value, &mut locations, &mut visited)?;
        }
        OwnershipTerminator::Match { scrutinee, .. } => {
            collect_aggregate_child_locations(function, *scrutinee, &mut locations, &mut visited)?;
        }
        OwnershipTerminator::ForNext { iterable, .. } => {
            collect_aggregate_child_locations(function, *iterable, &mut locations, &mut visited)?;
        }
        _ => {}
    }

    for instruction in &block.instructions {
        match instruction {
            OwnershipInstruction::Operation(OwnershipOperation::Declare { value, .. })
            | OwnershipInstruction::Operation(OwnershipOperation::AssignLocal { value, .. })
            | OwnershipInstruction::Operation(OwnershipOperation::Evaluate(value))
            | OwnershipInstruction::Operation(OwnershipOperation::AssignPlace { value, .. }) => {
                collect_aggregate_child_locations(function, *value, &mut locations, &mut visited)?;
            }
            OwnershipInstruction::Operation(OwnershipOperation::Invoke { call }) => {
                let call_expr = expr(function, *call)?;
                if let FrontendExpressionKind::Call {
                    callee,
                    arguments,
                    argument_modes,
                    receiver_mode,
                    ..
                } = &call_expr.kind
                {
                    for (index, argument) in arguments.iter().enumerate() {
                        collect_aggregate_child_locations(
                            function,
                            *argument,
                            &mut locations,
                            &mut visited,
                        )?;
                        if argument_modes.get(index) == Some(&ParamMode::Own)
                            && is_owned_value(function, *argument)
                        {
                            locations.insert(location_for_consumed_value(function, *argument)?);
                        }
                    }
                    if let (FrontendCallable::Method { receiver, .. }, Some(ParamMode::Own)) =
                        (callee, receiver_mode)
                    {
                        if is_owned_value(function, *receiver) {
                            locations.insert(location_for_consumed_value(function, *receiver)?);
                        }
                        collect_aggregate_child_locations(
                            function,
                            *receiver,
                            &mut locations,
                            &mut visited,
                        )?;
                    }
                }
            }
            OwnershipInstruction::Event(
                OwnershipEvent::Move { place }
                | OwnershipEvent::Read { place }
                | OwnershipEvent::BorrowShared { origin: place, .. }
                | OwnershipEvent::BorrowMut { origin: place, .. }
                | OwnershipEvent::Drop { place, .. },
            ) => {
                let location = location_for_place(place);
                for expression in &function.expressions {
                    if matches!(
                        expression.kind,
                        FrontendExpressionKind::List(_) | FrontendExpressionKind::Map(_)
                    ) && location_for_value(function, expression.id)? == location
                    {
                        collect_aggregate_child_locations(
                            function,
                            expression.id,
                            &mut locations,
                            &mut visited,
                        )?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(locations)
}

fn lower_function(
    function: &FrontendFunction,
    function_index: u32,
    layouts: &[FrontendTypeLayout],
    external_calls: &[String],
) -> Result<OwnerFunction, String> {
    let mut definitions = Vec::new();
    let mut definition_ids = BTreeSet::new();

    for (parameter_index, parameter) in function.params.iter().enumerate() {
        let local = function
            .locals
            .get(parameter.local.0 as usize)
            .ok_or_else(|| format!("parámetro con LocalId {} inexistente", parameter.local.0))?;
        if parameter.mode == ParamMode::Own && local.ty.is_resource() {
            let parameter_index = u32::try_from(parameter_index)
                .map_err(|_| "demasiados parámetros para identificar propietarios".to_string())?;
            let id = owner_id(
                function_index,
                parameter_index,
                OwnerIdentityKind::Parameter,
            );
            if !definition_ids.insert(id) {
                return Err("identidad de parámetro duplicada".into());
            }
            definitions.push(OwnerDefinition {
                id,
                ty: local.ty.clone(),
                origin: OwnerOrigin::OwnParameter {
                    local: parameter.local,
                },
                location: OwnerLocation::Local(parameter.local),
            });
        }
    }

    for item in &function.expressions {
        if is_owned_value(function, item.id)
            && !matches!(item.kind, FrontendExpressionKind::Local(_))
        {
            let definition = value_definition(function, function_index, item.id)?;
            if !definition_ids.insert(definition.id) {
                return Err(format!("identidad duplicada para ValueId {}", item.id.0));
            }
            definitions.push(definition);
        }
    }

    let mut init_owners = BTreeMap::new();
    let mut init_sites: BTreeMap<LocalId, u32> = BTreeMap::new();
    let mut next_owner_index = match definitions
        .iter()
        .filter(|definition| definition.id.kind == OwnerIdentityKind::LocalStorage)
        .map(|definition| definition.id.index)
        .max()
    {
        Some(index) => index.checked_add(1).ok_or_else(|| {
            "se agotaron los índices de identidad de almacenamiento local".to_string()
        })?,
        None => 0,
    };
    for cfg_block in &function.ownership_cfg.blocks {
        for (instruction_index, instruction) in cfg_block.instructions.iter().enumerate() {
            if let OwnershipInstruction::Event(OwnershipEvent::Init { place }) = instruction {
                if let Some(local) = function.locals.get(place.local.0 as usize) {
                    if local.ty.is_resource() {
                        let site = init_sites.entry(place.local).or_default();
                        let owner = owner_id(
                            function_index,
                            next_owner_index,
                            OwnerIdentityKind::LocalStorage,
                        );
                        next_owner_index = next_owner_index.checked_add(1).ok_or_else(|| {
                            "se agotaron los índices de identidad de almacenamiento local"
                                .to_string()
                        })?;
                        let current_site = *site;
                        *site = site.checked_add(1).ok_or_else(|| {
                            "se agotaron los sitios de inicialización de propietario".to_string()
                        })?;
                        definitions.push(OwnerDefinition {
                            id: owner,
                            ty: local.ty.clone(),
                            origin: OwnerOrigin::LocalStorage {
                                local: place.local,
                                site: current_site,
                            },
                            location: OwnerLocation::Local(place.local),
                        });
                        init_owners.insert((cfg_block.id, instruction_index), owner);
                    }
                }
            }
        }
    }

    let mut owner_local_refs = BTreeSet::new();
    for cfg_block in &function.ownership_cfg.blocks {
        for instruction in &cfg_block.instructions {
            if let OwnershipInstruction::Event(OwnershipEvent::Move { place }) = instruction {
                owner_local_refs.insert(place.local);
            }
        }
    }
    for item in &function.expressions {
        if let FrontendExpressionKind::Local(local_id) = &item.kind {
            if is_owned_value(function, item.id) {
                owner_local_refs.insert(*local_id);
            }
        }
    }
    for (value, local_id) in &function.temporary_values {
        if is_owned_value(function, *value) {
            owner_local_refs.insert(*local_id);
        }
    }
    for local_id in owner_local_refs {
        let location = OwnerLocation::Local(local_id);
        let has_definition = definitions
            .iter()
            .any(|definition| definition.location == location);
        let is_parameter = function
            .params
            .iter()
            .any(|parameter| parameter.local == local_id);
        if !has_definition && !is_parameter {
            if let Some(local) = function
                .locals
                .get(local_id.0 as usize)
                .filter(|local| local.ty.is_resource())
            {
                let owner = owner_id(
                    function_index,
                    next_owner_index,
                    OwnerIdentityKind::LocalStorage,
                );
                next_owner_index = next_owner_index.checked_add(1).ok_or_else(|| {
                    "se agotaron los índices de identidad de almacenamiento local".to_string()
                })?;
                definitions.push(OwnerDefinition {
                    id: owner,
                    ty: local.ty.clone(),
                    origin: OwnerOrigin::LocalStorage {
                        local: local_id,
                        site: u32::MAX,
                    },
                    location,
                });
            }
        }
    }

    let mut tracked_locations: BTreeSet<OwnerLocation> = definitions
        .iter()
        .map(|definition| definition.location.clone())
        .collect();
    for (value, local) in &function.temporary_values {
        if is_owned_value(function, *value) {
            tracked_locations.insert(OwnerLocation::Local(*local));
        }
    }
    for parameter in &function.params {
        if parameter.mode == ParamMode::Own
            && function
                .locals
                .get(parameter.local.0 as usize)
                .is_some_and(|local| local.ty.is_resource())
        {
            tracked_locations.insert(OwnerLocation::Local(parameter.local));
        }
    }
    for block in &function.ownership_cfg.blocks {
        for instruction in &block.instructions {
            if let OwnershipInstruction::Event(OwnershipEvent::AssumeVariant { place, variant }) =
                instruction
            {
                for (index, _) in variant_payload_types(function, layouts, place, variant)? {
                    tracked_locations.insert(OwnerLocation::VariantField {
                        base: Box::new(location_for_place(place)),
                        variant: variant.clone(),
                        index,
                    });
                }
            }
            if let OwnershipInstruction::Operation(operation) = instruction {
                match operation {
                    OwnershipOperation::Declare { local, value }
                    | OwnershipOperation::AssignLocal { local, value }
                        if is_owned_value(function, *value) =>
                    {
                        tracked_locations.insert(OwnerLocation::Local(*local));
                    }
                    OwnershipOperation::AssignPlace { target, value }
                        if is_owned_value(function, *value) =>
                    {
                        tracked_locations.insert(location_for_value(function, *target)?);
                    }
                    OwnershipOperation::BindPattern { source, local }
                        if function
                            .locals
                            .get(local.0 as usize)
                            .is_some_and(|decl| decl.ty.is_resource()) =>
                    {
                        tracked_locations.insert(location_for_place(source));
                        tracked_locations.insert(OwnerLocation::Local(*local));
                    }
                    _ => {}
                }
            }
        }
    }
    let mut tracked_loans = BTreeSet::new();
    for block in &function.ownership_cfg.blocks {
        for instruction in &block.instructions {
            if let OwnershipInstruction::Event(
                OwnershipEvent::BorrowShared { loan, origin, .. }
                | OwnershipEvent::BorrowMut { loan, origin, .. },
            ) = instruction
            {
                if tracked_locations.contains(&location_for_place(origin)) {
                    tracked_loans.insert(*loan);
                }
            }
        }
    }
    let mut blocks = Vec::with_capacity(function.ownership_cfg.blocks.len());
    for block in &function.ownership_cfg.blocks {
        let deferred_transfer_locations = collect_block_deferred_transfers(function, block)?;
        let mut payloads_emitted = BTreeSet::new();
        let mut actions = Vec::new();
        if block.id == function.ownership_cfg.entry {
            for parameter in &function.params {
                if parameter.mode == ParamMode::Own {
                    if let Some(definition) = definitions.iter().find(|definition| {
                        definition.origin
                            == (OwnerOrigin::OwnParameter {
                                local: parameter.local,
                            })
                    }) {
                        actions.push(OwnerAction::AcquireParameter {
                            owner: definition.id,
                            local: parameter.local,
                        });
                    }
                }
            }
        }

        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            match instruction {
                OwnershipInstruction::Event(event) => match event {
                    OwnershipEvent::Read { place }
                        if tracked_locations.contains(&location_for_place(place)) =>
                    {
                        actions.push(OwnerAction::Read {
                            place: place.clone(),
                        })
                    }
                    OwnershipEvent::Read { .. } => {}
                    OwnershipEvent::Move { place }
                        if tracked_locations.contains(&location_for_place(place))
                            && !matches!(&block.terminator, OwnershipTerminator::Try { operand, .. }
                            if location_for_value(function, *operand).ok().as_ref() == Some(&location_for_place(place))) =>
                    {
                        let location = location_for_place(place);
                        if let Some(value) = definitions.iter().find_map(|definition| {
                            let OwnerOrigin::SsaValue { value } = &definition.origin else {
                                return None;
                            };
                            let value = *value;
                            if definition.location != location || payloads_emitted.contains(&value)
                            {
                                return None;
                            }
                            is_materialized_expression(function, value).then_some(value)
                        }) {
                            payloads_emitted.insert(value);
                            let definition = value_definition(function, function_index, value)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id,
                                value,
                                location: definition.location.clone(),
                            });
                            append_aggregate_payload_actions(
                                function,
                                function_index,
                                value,
                                &mut actions,
                            )?;
                        }
                        actions.push(OwnerAction::Move {
                            place: place.clone(),
                        });
                        match &block.terminator {
                            OwnershipTerminator::Return(Some(value))
                                if location_for_value(function, *value).ok().as_ref()
                                    == Some(&location) =>
                            {
                                actions.push(OwnerAction::Return {
                                    source: location.clone(),
                                    value: *value,
                                });
                            }
                            OwnershipTerminator::Propagate { operand, .. }
                                if location_for_value(function, *operand).ok().as_ref()
                                    == Some(&location) =>
                            {
                                actions.push(OwnerAction::Propagate {
                                    source: location.clone(),
                                    operand: *operand,
                                });
                            }
                            _ => {}
                        }
                    }
                    OwnershipEvent::BorrowShared { loan, origin, .. }
                        if tracked_loans.contains(loan) =>
                    {
                        let location = location_for_place(origin);
                        if let Some(value) = definitions.iter().find_map(|definition| {
                            let OwnerOrigin::SsaValue { value } = &definition.origin else {
                                return None;
                            };
                            let value = *value;
                            (definition.location == location
                                && matches!(
                                    expr(function, value).ok()?.kind,
                                    FrontendExpressionKind::List(_)
                                        | FrontendExpressionKind::Map(_)
                                ))
                            .then_some(value)
                        }) {
                            if payloads_emitted.insert(value) {
                                let definition = value_definition(function, function_index, value)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value,
                                    location: definition.location.clone(),
                                });
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    value,
                                    &mut actions,
                                )?;
                            }
                        }
                        actions.push(OwnerAction::Borrow {
                            place: origin.clone(),
                            loan: *loan,
                            mutable: false,
                        });
                    }
                    OwnershipEvent::BorrowMut { loan, origin, .. }
                        if tracked_loans.contains(loan) =>
                    {
                        let location = location_for_place(origin);
                        if let Some(value) = definitions.iter().find_map(|definition| {
                            let OwnerOrigin::SsaValue { value } = &definition.origin else {
                                return None;
                            };
                            let value = *value;
                            (definition.location == location
                                && matches!(
                                    expr(function, value).ok()?.kind,
                                    FrontendExpressionKind::List(_)
                                        | FrontendExpressionKind::Map(_)
                                ))
                            .then_some(value)
                        }) {
                            if payloads_emitted.insert(value) {
                                let definition = value_definition(function, function_index, value)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value,
                                    location: definition.location.clone(),
                                });
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    value,
                                    &mut actions,
                                )?;
                            }
                        }
                        actions.push(OwnerAction::Borrow {
                            place: origin.clone(),
                            loan: *loan,
                            mutable: true,
                        });
                    }
                    OwnershipEvent::EndBorrow { loan } if tracked_loans.contains(loan) => actions
                        .push(OwnerAction::EndBorrow {
                            loan: *loan,
                            conditional: false,
                        }),
                    OwnershipEvent::EndBorrowIfActive { loan } if tracked_loans.contains(loan) => {
                        actions.push(OwnerAction::EndBorrow {
                            loan: *loan,
                            conditional: true,
                        })
                    }
                    OwnershipEvent::Drop { place, .. }
                        if tracked_locations.contains(&location_for_place(place))
                            && !deferred_transfer_locations
                                .contains(&location_for_place(place))
                            && !matches!(&block.terminator, OwnershipTerminator::Try { operand, .. }
                            if location_for_value(function, *operand).ok().as_ref() == Some(&location_for_place(place))) =>
                    {
                        actions.push(OwnerAction::Drop {
                            place: place.clone(),
                            conditional: true,
                        })
                    }
                    OwnershipEvent::BorrowShared { .. }
                    | OwnershipEvent::BorrowMut { .. }
                    | OwnershipEvent::EndBorrow { .. }
                    | OwnershipEvent::EndBorrowIfActive { .. }
                    | OwnershipEvent::Drop { .. }
                    | OwnershipEvent::Move { .. } => {}
                    OwnershipEvent::AssumeVariant { place, variant } => {
                        let payloads = variant_payload_types(function, layouts, place, variant)?;
                        if !payloads.is_empty()
                            && tracked_locations.contains(&location_for_place(place))
                        {
                            actions.push(OwnerAction::AssumeVariant {
                                place: place.clone(),
                                variant: variant.clone(),
                                payloads,
                            });
                        }
                    }
                    OwnershipEvent::Init { place } => {
                        if let Some(owner) = init_owners.get(&(block.id, instruction_index)) {
                            actions.push(OwnerAction::Init {
                                place: place.clone(),
                                owner: *owner,
                            });
                        }
                    }
                },
                OwnershipInstruction::Operation(operation) => match operation {
                    OwnershipOperation::Declare { local, value } => {
                        if is_owned_value(function, *value) {
                            if payloads_emitted.insert(*value) {
                                if is_materialized_expression(function, *value) {
                                    let definition =
                                        value_definition(function, function_index, *value)?;
                                    actions.push(OwnerAction::Materialize {
                                        owner: definition.id,
                                        value: *value,
                                        location: definition.location.clone(),
                                    });
                                }
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    *value,
                                    &mut actions,
                                )?;
                            }
                            actions.push(OwnerAction::Bind {
                                source: location_for_value(function, *value)?,
                                destination: OwnerLocation::Local(*local),
                            });
                        }
                    }
                    OwnershipOperation::AssignLocal { local, value } => {
                        if is_owned_value(function, *value) {
                            if payloads_emitted.insert(*value) {
                                if is_materialized_expression(function, *value) {
                                    let definition =
                                        value_definition(function, function_index, *value)?;
                                    actions.push(OwnerAction::Materialize {
                                        owner: definition.id,
                                        value: *value,
                                        location: definition.location.clone(),
                                    });
                                }
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    *value,
                                    &mut actions,
                                )?;
                            }
                            actions.push(OwnerAction::Replace {
                                source: location_for_value(function, *value)?,
                                destination: OwnerLocation::Local(*local),
                            });
                        }
                    }
                    OwnershipOperation::BindPattern { source, local } => {
                        actions.push(OwnerAction::Bind {
                            source: location_for_place(source),
                            destination: OwnerLocation::Local(*local),
                        });
                    }
                    OwnershipOperation::AssignPlace { target, value } => {
                        match &expr(function, *target)?.kind {
                            FrontendExpressionKind::Index { base, index } => {
                                let container = location_for_value(function, *base)?;
                                if is_owned_value(function, *index) {
                                    if is_materialized_expression(function, *index) {
                                        let definition =
                                            value_definition(function, function_index, *index)?;
                                        actions.push(OwnerAction::Materialize {
                                            owner: definition.id,
                                            value: *index,
                                            location: definition.location.clone(),
                                        });
                                    }
                                    actions.push(OwnerAction::StoreField {
                                        source: location_for_value(function, *index)?,
                                        destination: OwnerLocation::DynamicPayload {
                                            base: Box::new(container.clone()),
                                            operation: *target,
                                            index: 0,
                                        },
                                    });
                                }
                                if is_owned_value(function, *value) {
                                    if is_materialized_expression(function, *value) {
                                        let definition =
                                            value_definition(function, function_index, *value)?;
                                        actions.push(OwnerAction::Materialize {
                                            owner: definition.id,
                                            value: *value,
                                            location: definition.location.clone(),
                                        });
                                    }
                                    actions.push(OwnerAction::StoreField {
                                        source: location_for_value(function, *value)?,
                                        destination: OwnerLocation::DynamicPayload {
                                            base: Box::new(container),
                                            operation: *target,
                                            index: 1,
                                        },
                                    });
                                }
                            }
                            _ if is_owned_value(function, *value) => {
                                let source = location_for_value(function, *value)?;
                                let destination = location_for_value(function, *target)?;
                                if is_materialized_expression(function, *value) {
                                    let definition =
                                        value_definition(function, function_index, *value)?;
                                    actions.push(OwnerAction::Materialize {
                                        owner: definition.id,
                                        value: *value,
                                        location: definition.location.clone(),
                                    });
                                }
                                if matches!(
                                    destination,
                                    OwnerLocation::Field { .. }
                                        | OwnerLocation::VariantField { .. }
                                        | OwnerLocation::GenericPayload { .. }
                                        | OwnerLocation::DynamicPayload { .. }
                                        | OwnerLocation::DynamicIndex { .. }
                                ) {
                                    actions.push(OwnerAction::StoreField {
                                        source,
                                        destination,
                                    });
                                } else {
                                    actions.push(OwnerAction::Bind {
                                        source,
                                        destination,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                    OwnershipOperation::Invoke { call } => {
                        let call_expr = expr(function, *call)?;
                        if let FrontendExpressionKind::Call {
                            callee,
                            arguments,
                            argument_modes,
                            expected_argument_types,
                            receiver_mode,
                            ..
                        } = &call_expr.kind
                        {
                            let name = callee_name(function, callee)?;
                            let wrapper_variant = match callee {
                                FrontendCallable::Named(name) if matches!(name.as_str(), "Some" | "Ok" | "Err") => Some(name.clone()),
                                FrontendCallable::Named(name) if layouts.iter().any(|layout| {
                                    layout.name == type_head(&call_expr.ty).unwrap_or("")
                                        && matches!(&layout.kind, FrontendTypeLayoutKind::Enum { variants }
                                            if variants.iter().any(|variant| variant.name == *name))
                                }) => Some(name.clone()),
                                _ => None,
                            };
                            let constructor = matches!(callee, FrontendCallable::Named(name) if name.chars().next().is_some_and(char::is_uppercase))
                                && wrapper_variant.is_none();
                            // Toda llamada que devuelve un recurso crea un propietario
                            // SSA, no solo los constructores y wrappers. Esto cubre
                            // retornos externos usados inmediatamente como payload de Ok/Some.
                            if call_expr.ty.is_resource() {
                                let definition = value_definition(function, function_index, *call)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value: *call,
                                    location: definition.location.clone(),
                                });
                            }
                            for (index, argument) in arguments.iter().enumerate() {
                                if argument_modes.get(index) == Some(&ParamMode::Own)
                                    && is_owned_value(function, *argument)
                                {
                                    let source = location_for_consumed_value(function, *argument)?;
                                    if let Some(variant) = &wrapper_variant {
                                        actions.push(OwnerAction::Wrap {
                                            source: location_for_consumed_value(
                                                function, *argument,
                                            )?,
                                            wrapper: *call,
                                            variant: variant.clone(),
                                            field_index: checked_index(index, "campo de variante")?,
                                        });
                                    } else if constructor {
                                        let field_name = layouts.iter().find(|layout| layout.name == type_head(&call_expr.ty).unwrap_or(""))
                                            .and_then(|layout| match &layout.kind {
                                                FrontendTypeLayoutKind::Struct { fields } => fields.get(index).map(|field| field.name.clone()),
                                                _ => None,
                                            })
                                            .ok_or_else(|| format!("constructor propietario {} sin campo/layout verificable para argumento {index}", name))?;
                                        actions.push(OwnerAction::StoreField {
                                            source,
                                            destination: OwnerLocation::Field {
                                                base: Box::new(location_for_value(
                                                    function, *call,
                                                )?),
                                                name: field_name,
                                            },
                                        });
                                    } else if let FrontendCallable::Method { receiver, .. } = callee
                                    {
                                        let receiver_head =
                                            type_head(&expr(function, *receiver)?.ty);
                                        if matches!(receiver_head, Some("List" | "Map")) {
                                            actions.push(OwnerAction::StoreField {
                                                source,
                                                destination: OwnerLocation::DynamicPayload {
                                                    base: Box::new(location_for_value(
                                                        function, *receiver,
                                                    )?),
                                                    operation: *call,
                                                    index: checked_index(
                                                        index,
                                                        "argumento de colección",
                                                    )?,
                                                },
                                            });
                                        } else {
                                            actions.push(OwnerAction::TransferCall {
                                                source,
                                                call: *call,
                                                callee: name.clone(),
                                                parameter_index: Some(checked_index(
                                                    index,
                                                    "parámetro de llamada",
                                                )?),
                                                argument_type: expected_argument_types
                                                    .get(index)
                                                    .cloned()
                                                    .unwrap_or(
                                                        expr(function, *argument)?.ty.clone(),
                                                    ),
                                            });
                                        }
                                    } else {
                                        actions.push(OwnerAction::TransferCall {
                                            source,
                                            call: *call,
                                            callee: name.clone(),
                                            parameter_index: Some(checked_index(
                                                index,
                                                "parámetro de llamada",
                                            )?),
                                            argument_type: expected_argument_types
                                                .get(index)
                                                .cloned()
                                                .unwrap_or(expr(function, *argument)?.ty.clone()),
                                        });
                                    }
                                }
                            }
                            if let (
                                FrontendCallable::Method { receiver, .. },
                                Some(ParamMode::Own),
                            ) = (callee, receiver_mode)
                            {
                                if is_owned_value(function, *receiver)
                                    && !matches!(
                                        type_head(&expr(function, *receiver)?.ty),
                                        Some("List" | "Map")
                                    )
                                {
                                    actions.push(OwnerAction::TransferCall {
                                        source: location_for_consumed_value(function, *receiver)?,
                                        call: *call,
                                        callee: name.clone(),
                                        parameter_index: None,
                                        argument_type: expr(function, *receiver)?.ty.clone(),
                                    });
                                }
                            }
                        }
                        if call_expr.ty.is_resource() {
                            let definition = value_definition(function, function_index, *call)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id,
                                value: *call,
                                location: definition.location.clone(),
                            });
                        }
                    }
                    OwnershipOperation::Evaluate(value) => {
                        if is_owned_value(function, *value)
                            && is_materialized_expression(function, *value)
                        {
                            if payloads_emitted.insert(*value) {
                                let definition =
                                    value_definition(function, function_index, *value)?;
                                actions.push(OwnerAction::Materialize {
                                    owner: definition.id,
                                    value: *value,
                                    location: definition.location.clone(),
                                });
                                append_aggregate_payload_actions(
                                    function,
                                    function_index,
                                    *value,
                                    &mut actions,
                                )?;
                            }
                            let location = location_for_value(function, *value)?;
                            let has_cfg_drop = block.instructions.iter().any(|candidate| {
                                matches!(candidate, OwnershipInstruction::Event(OwnershipEvent::Drop { place, .. })
                                    if location_for_place(place) == location)
                            });
                            let is_try_operand = matches!(
                                &block.terminator,
                                OwnershipTerminator::Try { operand, .. }
                                    if location_for_value(function, *operand).ok().as_ref() == Some(&location)
                            );
                            if !has_cfg_drop && !is_try_operand {
                                actions.push(OwnerAction::DropLocation {
                                    location,
                                    conditional: false,
                                });
                            }
                        }
                    }
                },
            }
        }

        match &block.terminator {
            OwnershipTerminator::Return(Some(value))
                if is_owned_value(function, *value)
                    && !actions.iter().any(|action| matches!(action, OwnerAction::Return { value: returned, .. } if returned == value)) =>
            {
                actions.push(OwnerAction::Return { source: location_for_value(function, *value)?, value: *value });
            }
            OwnershipTerminator::Propagate { operand, .. }
                if is_owned_value(function, *operand)
                    && !actions.iter().any(|action| matches!(action, OwnerAction::Propagate { operand: propagated, .. } if propagated == operand)) =>
            {
                actions.push(OwnerAction::Propagate { source: location_for_value(function, *operand)?, operand: *operand });
            }
            _ => {}
        }
        blocks.push(OwnerBlock {
            id: block.id,
            actions,
            terminator: block.terminator.clone(),
        });
    }

    for cfg_block in &function.ownership_cfg.blocks {
        if let OwnershipTerminator::Try {
            operand,
            result,
            success,
            error,
            ..
        } = &cfg_block.terminator
        {
            if is_owned_value(function, *operand) {
                let try_value = expr(function, *result)?;
                if !matches!(&try_value.kind, FrontendExpressionKind::Try(value) if *value == *operand)
                {
                    return Err(format!(
                        "Try ValueId {} no corresponde al operando ValueId {}",
                        result.0, operand.0
                    ));
                }
                let payload_type = match &expr(function, *operand)?.ty {
                    Type::Vega { head, args, .. } if head == "Result" => args
                        .first()
                        .cloned()
                        .unwrap_or_else(|| Type::Unknown("Result sin payload Ok".into())),
                    _ => Type::Unknown("payload Ok de Try no resuelto".into()),
                };
                let success_block = blocks
                    .iter_mut()
                    .find(|block| block.id == *success)
                    .ok_or_else(|| format!("bloque success {success} de Try inexistente"))?;
                let source = location_for_value(function, *operand)?;
                let first_drop = success_block
                    .actions
                    .iter()
                    .position(|action| match action {
                        OwnerAction::Drop { place, .. } => {
                            let location = location_for_place(place);
                            location == source || is_descendant(&source, &location)
                        }
                        OwnerAction::DropLocation { location, .. } => {
                            location == &source || is_descendant(&source, location)
                        }
                        _ => false,
                    });
                let before_drop = first_drop.unwrap_or(success_block.actions.len());
                let mut insert_at = success_block
                    .actions
                    .iter()
                    .enumerate()
                    .take(before_drop)
                    .filter_map(|(index, action)| {
                        matches!(action, OwnerAction::EndBorrow { .. }).then_some(index + 1)
                    })
                    .next_back()
                    .unwrap_or(0);
                if is_owned_value(function, *operand)
                    && is_materialized_expression(function, *operand)
                {
                    let definition = value_definition(function, function_index, *operand)?;
                    success_block.actions.insert(
                        insert_at,
                        OwnerAction::Materialize {
                            owner: definition.id,
                            value: *operand,
                            location: definition.location.clone(),
                        },
                    );
                    insert_at += 1;
                }
                success_block.actions.insert(
                    insert_at,
                    OwnerAction::UnwrapTry {
                        source,
                        result: location_for_value(function, *result)?,
                        payload_type,
                    },
                );
                if let Some(error_block) = blocks.iter_mut().find(|block| block.id == *error) {
                    if let Some(propagate_at) = error_block.actions.iter().position(|action|
                        matches!(action, OwnerAction::Propagate { operand: value, .. } if *value == *operand))
                    {
                        if is_owned_value(function, *operand) && is_materialized_expression(function, *operand) {
                            let definition = value_definition(function, function_index, *operand)?;
                            error_block.actions.insert(propagate_at, OwnerAction::Materialize {
                                owner: definition.id, value: *operand, location: definition.location.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    // Los temporales SSA no siempre pertenecen a un scope léxico. En cada
    // salida terminal se programa su Drop condicional: si ya se movieron a un
    // contenedor/retorno, el slot está vacío y no se destruye dos veces.
    let temporary_locations: BTreeSet<_> = function
        .temporary_values
        .iter()
        .filter(|(value, _)| is_owned_value(function, *value))
        .map(|(_, local)| OwnerLocation::Local(*local))
        .filter(|location| tracked_locations.contains(location))
        .collect();
    for block in &mut blocks {
        if matches!(
            block.terminator,
            OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable
        ) {
            for location in &temporary_locations {
                let already_dropped = block.actions.iter().any(|action| match action {
                    OwnerAction::Drop { place, .. } => location_for_place(place) == *location,
                    OwnerAction::DropLocation {
                        location: dropped, ..
                    } => dropped == location,
                    _ => false,
                });
                if !already_dropped {
                    block.actions.push(OwnerAction::DropLocation {
                        location: location.clone(),
                        conditional: true,
                    });
                }
            }
        }
    }

    let value_bindings = function
        .expressions
        .iter()
        .filter(|item| is_owned_value(function, item.id))
        .map(|item| {
            let location = location_for_value(function, item.id)?;
            let owner = definitions.iter().find_map(|definition| {
                let value = match &definition.origin {
                    OwnerOrigin::SsaValue { value } | OwnerOrigin::Field { value, .. } => {
                        Some(*value)
                    }
                    _ => None,
                };
                (value == Some(item.id)).then_some(definition.id)
            });
            Ok(OwnerValueBinding {
                value: item.id,
                ty: item.ty.clone(),
                location,
                owner,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    Ok(OwnerFunction {
        name: function.name.clone(),
        function_index,
        return_type: function.return_type.clone(),
        parameters: function
            .params
            .iter()
            .filter_map(|parameter| {
                function
                    .locals
                    .get(parameter.local.0 as usize)
                    .map(|local| (parameter.local, parameter.mode, local.ty.clone()))
            })
            .collect(),
        temporary_values: function.temporary_values.clone(),
        value_bindings,
        definitions,
        tracked_locations: tracked_locations.into_iter().collect(),
        tracked_loans: tracked_loans.into_iter().collect(),
        external_calls: external_calls.to_vec(),
        blocks,
        entry: function.ownership_cfg.entry,
    })
}

pub fn lower(module: &FrontendModule) -> Result<OwnerModule, Vec<OwnerModelError>> {
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    for (index, function) in module.functions.iter().enumerate() {
        match u32::try_from(index)
            .map_err(|_| "demasiadas funciones".to_string())
            .and_then(|index| {
                lower_function(function, index, &module.layouts, &module.external_calls)
            }) {
            Ok(function) => functions.push(function),
            Err(message) => errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message,
            }),
        }
    }
    if errors.is_empty() {
        Ok(OwnerModule { functions })
    } else {
        Err(errors)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FlowState {
    locations: BTreeMap<OwnerLocation, OwnerId>,
    transit: BTreeMap<OwnerLocation, OwnerId>,
    states: BTreeMap<OwnerId, OwnerState>,
    loans: BTreeMap<LoanId, (OwnerId, bool)>,
}

fn take_owner(state: &mut FlowState, location: &OwnerLocation) -> Result<OwnerId, String> {
    let in_transit = state.transit.contains_key(location);
    let owner = state
        .transit
        .get(location)
        .or_else(|| state.locations.get(location))
        .copied()
        .ok_or_else(|| format!("no existe propietario válido en {location:?}"))?;
    if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
        return Err(format!(
            "no se puede transferir {owner:?} mientras tiene préstamos activos"
        ));
    }
    if in_transit {
        if state.states.get(&owner) != Some(&OwnerState::InTransit) {
            return Err(format!(
                "el propietario en tránsito {owner:?} tiene un estado inválido"
            ));
        }
        state.transit.remove(location);
        return Ok(owner);
    }
    if !matches!(
        state.states.get(&owner),
        Some(OwnerState::Valid | OwnerState::BorrowedShared)
    ) {
        return Err(format!(
            "el propietario {owner:?} no está disponible para transferencia"
        ));
    }
    state.locations.remove(location);
    state.states.insert(owner, OwnerState::InTransit);
    Ok(owner)
}

fn successors(terminator: &OwnershipTerminator) -> Vec<u32> {
    match terminator {
        OwnershipTerminator::Jump(target) => vec![*target],
        OwnershipTerminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![*then_block, *else_block],
        OwnershipTerminator::Match {
            arms, otherwise, ..
        } => arms
            .iter()
            .map(|(_, target)| *target)
            .chain(std::iter::once(*otherwise))
            .collect(),
        OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
        OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
        OwnershipTerminator::Return(_)
        | OwnershipTerminator::Propagate { .. }
        | OwnershipTerminator::Unreachable => Vec::new(),
    }
}

fn join_states(
    left: &FlowState,
    right: &FlowState,
    function: u32,
    block: u32,
    identities: &mut OwnerIdentityRegistry,
) -> Result<FlowState, String> {
    if left == right {
        return Ok(left.clone());
    }
    let mut joined = FlowState::default();
    let mut locations = BTreeSet::new();
    locations.extend(left.locations.keys().cloned());
    locations.extend(right.locations.keys().cloned());
    locations.extend(left.transit.keys().cloned());
    locations.extend(right.transit.keys().cloned());
    let mut remap = BTreeMap::new();

    for location in locations {
        let left_owner = left
            .locations
            .get(&location)
            .or_else(|| left.transit.get(&location))
            .copied();
        let right_owner = right
            .locations
            .get(&location)
            .or_else(|| right.transit.get(&location))
            .copied();
        match (left_owner, right_owner) {
            (Some(a), Some(b)) if a == b => {
                joined.locations.insert(location, a);
                let sa = left
                    .states
                    .get(&a)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let sb = right
                    .states
                    .get(&b)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let merged = match (sa, sb) {
                    (OwnerState::Valid, OwnerState::InTransit)
                    | (OwnerState::InTransit, OwnerState::Valid)
                    | (OwnerState::Valid, OwnerState::Valid)
                    | (OwnerState::InTransit, OwnerState::InTransit) => OwnerState::Valid,
                    (OwnerState::BorrowedShared, OwnerState::BorrowedShared) => {
                        OwnerState::BorrowedShared
                    }
                    (OwnerState::BorrowedMutable, OwnerState::BorrowedMutable) => {
                        OwnerState::BorrowedMutable
                    }
                    (x, y) if x == y => x,
                    _ => OwnerState::MaybeValid,
                };
                joined.states.insert(a, merged);
            }
            (Some(a), Some(b)) => {
                let phi = identities.phi(function, block, &location, [Some(a), Some(b)])?;
                if phi == a || phi == b {
                    let merged = OwnerState::Valid;
                    joined.locations.insert(location, phi);
                    joined.states.insert(phi, merged);
                    remap.insert(a, phi);
                    remap.insert(b, phi);
                    if a != phi {
                        joined.states.insert(a, OwnerState::Moved);
                    }
                    if b != phi {
                        joined.states.insert(b, OwnerState::Moved);
                    }
                    continue;
                }
                let sa = left
                    .states
                    .get(&a)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let sb = right
                    .states
                    .get(&b)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let merged = if matches!(
                    sa,
                    OwnerState::Valid | OwnerState::InTransit | OwnerState::BorrowedShared
                ) && matches!(
                    sb,
                    OwnerState::Valid | OwnerState::InTransit | OwnerState::BorrowedShared
                ) {
                    OwnerState::Valid
                } else {
                    OwnerState::MaybeValid
                };
                joined.locations.insert(location, phi);
                joined.states.insert(phi, merged);
                remap.insert(a, phi);
                remap.insert(b, phi);
                joined.states.insert(a, OwnerState::Moved);
                joined.states.insert(b, OwnerState::Moved);
            }
            (Some(owner), None) | (None, Some(owner)) => {
                let phi = identities.phi(function, block, &location, [Some(owner), None])?;
                joined.locations.insert(location, phi);
                joined.states.insert(phi, OwnerState::MaybeValid);
                remap.insert(owner, phi);
                if owner != phi {
                    joined.states.insert(owner, OwnerState::Moved);
                }
            }
            (None, None) => {}
        }
    }

    let mut loans = BTreeMap::new();
    for (loan, (owner, mutable)) in left.loans.iter().chain(right.loans.iter()) {
        let mapped = remap.get(owner).copied().unwrap_or(*owner);
        loans.entry(*loan).or_insert((mapped, *mutable));
    }
    joined.loans = loans;

    let mut owners = BTreeSet::new();
    owners.extend(left.states.keys().copied());
    owners.extend(right.states.keys().copied());
    for owner in owners {
        joined.states.entry(owner).or_insert_with(|| {
            let a = left
                .states
                .get(&owner)
                .copied()
                .unwrap_or(OwnerState::Uninitialized);
            let b = right
                .states
                .get(&owner)
                .copied()
                .unwrap_or(OwnerState::Uninitialized);
            if a == b {
                a
            } else {
                OwnerState::MaybeValid
            }
        });
    }
    Ok(joined)
}

fn is_descendant(candidate: &OwnerLocation, parent: &OwnerLocation) -> bool {
    match candidate {
        OwnerLocation::Field { base, .. }
        | OwnerLocation::VariantField { base, .. }
        | OwnerLocation::GenericPayload { base, .. }
        | OwnerLocation::DynamicPayload { base, .. }
        | OwnerLocation::DynamicIndex { base } => {
            base.as_ref() == parent || is_descendant(base, parent)
        }
        OwnerLocation::Local(_) | OwnerLocation::Temporary(_) => false,
    }
}

fn rebase_location(
    candidate: &OwnerLocation,
    from: &OwnerLocation,
    to: &OwnerLocation,
) -> Option<OwnerLocation> {
    if candidate == from {
        return Some(to.clone());
    }
    match candidate {
        OwnerLocation::Field { base, name } => {
            rebase_location(base, from, to).map(|base| OwnerLocation::Field {
                base: Box::new(base),
                name: name.clone(),
            })
        }
        OwnerLocation::VariantField {
            base,
            variant,
            index,
        } => rebase_location(base, from, to).map(|base| OwnerLocation::VariantField {
            base: Box::new(base),
            variant: variant.clone(),
            index: *index,
        }),
        OwnerLocation::GenericPayload { base, index } => {
            rebase_location(base, from, to).map(|base| OwnerLocation::GenericPayload {
                base: Box::new(base),
                index: *index,
            })
        }
        OwnerLocation::DynamicPayload {
            base,
            operation,
            index,
        } => rebase_location(base, from, to).map(|base| OwnerLocation::DynamicPayload {
            base: Box::new(base),
            operation: *operation,
            index: *index,
        }),
        OwnerLocation::DynamicIndex { base } => {
            rebase_location(base, from, to).map(|base| OwnerLocation::DynamicIndex {
                base: Box::new(base),
            })
        }
        OwnerLocation::Local(_) | OwnerLocation::Temporary(_) => None,
    }
}

fn rebase_descendants(
    state: &mut FlowState,
    from: &OwnerLocation,
    to: &OwnerLocation,
) -> Result<(), String> {
    let descendants: Vec<_> = state
        .locations
        .keys()
        .chain(state.transit.keys())
        .filter(|candidate| is_descendant(candidate, from))
        .cloned()
        .collect();
    let mut rebased = Vec::new();
    for old in descendants {
        let new = rebase_location(&old, from, to)
            .ok_or_else(|| format!("no se pudo reubicar el propietario anidado {old:?}"))?;
        let owner = state
            .locations
            .remove(&old)
            .or_else(|| state.transit.remove(&old))
            .ok_or_else(|| {
                format!("propietario anidado desapareció durante transferencia: {old:?}")
            })?;
        rebased.push((new, owner));
    }
    for (location, owner) in rebased {
        if state.locations.insert(location.clone(), owner).is_some() {
            return Err(format!(
                "colisión al transferir propietario anidado a {location:?}"
            ));
        }
        if matches!(state.states.get(&owner), Some(OwnerState::PartiallyMoved)) {
            state.states.insert(owner, OwnerState::Valid);
        }
    }
    Ok(())
}

fn transfer_descendants(state: &mut FlowState, parent: &OwnerLocation, terminal: OwnerState) {
    let descendants: Vec<_> = state
        .locations
        .keys()
        .chain(state.transit.keys())
        .filter(|candidate| is_descendant(candidate, parent))
        .cloned()
        .collect();
    for location in descendants {
        if let Some(owner) = state
            .locations
            .remove(&location)
            .or_else(|| state.transit.remove(&location))
        {
            state.states.insert(owner, terminal);
        }
    }
}

fn take_owner_with_definitions(
    state: &mut FlowState,
    location: &OwnerLocation,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    temporary_values: &[(ValueId, LocalId)],
) -> Result<OwnerId, String> {
    if state.locations.contains_key(location) || state.transit.contains_key(location) {
        return take_owner(state, location);
    }

    let mut candidate_ids = Vec::new();
    candidate_ids.extend(
        definitions
            .values()
            .filter(|definition| definition.location == *location)
            .map(|definition| definition.id),
    );
    if let OwnerLocation::Local(local) = location {
        for (value, temporary_local) in temporary_values {
            if temporary_local == local {
                if let Some(id) = definitions.values().find_map(|definition| {
                    let matches_value = match &definition.origin {
                        OwnerOrigin::SsaValue { value: candidate }
                        | OwnerOrigin::Field {
                            value: candidate, ..
                        } => candidate == value,
                        _ => false,
                    };
                    (matches_value && definition.location == *location).then_some(definition.id)
                }) {
                    if !candidate_ids.contains(&id) {
                        candidate_ids.push(id);
                    }
                }
            }
        }
    }

    for candidate in candidate_ids {
        if let Some(actual) = state
            .locations
            .iter()
            .find_map(|(actual, owner)| (*owner == candidate).then_some(actual.clone()))
        {
            let owner = state
                .locations
                .remove(&actual)
                .expect("active owner location");
            state.states.insert(owner, OwnerState::InTransit);
            state.transit.insert(location.clone(), owner);
            if actual != *location {
                rebase_descendants(state, &actual, location)?;
            }
            return take_owner(state, location);
        }
        if let Some(actual) = state
            .transit
            .iter()
            .find_map(|(actual, owner)| (*owner == candidate).then_some(actual.clone()))
        {
            let owner = state
                .transit
                .remove(&actual)
                .expect("in-transit owner location");
            state.transit.insert(location.clone(), owner);
            if actual != *location {
                rebase_descendants(state, &actual, location)?;
            }
            return take_owner(state, location);
        }
        let is_ssa_value = definitions.get(&candidate).is_some_and(|definition| {
            matches!(
                &definition.origin,
                OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. }
            )
        });
        if !state.states.contains_key(&candidate)
            || (is_ssa_value && state.states.get(&candidate) == Some(&OwnerState::Uninitialized))
        {
            if state.locations.contains_key(location) || state.transit.contains_key(location) {
                return Err(format!(
                    "no se puede materializar {candidate:?}: destino ocupado en {location:?}"
                ));
            }
            state.locations.insert(location.clone(), candidate);
            state.states.insert(candidate, OwnerState::Valid);
            return take_owner(state, location);
        }
    }
    take_owner(state, location)
}

fn refine_owner_on_variant_branch(state: &mut FlowState, location: &OwnerLocation) {
    let owner = state
        .locations
        .get(location)
        .or_else(|| state.transit.get(location))
        .copied();
    if let Some(owner) = owner {
        if state.states.get(&owner) == Some(&OwnerState::MaybeValid) {
            state.states.insert(owner, OwnerState::Valid);
        }
    }
}

fn drop_location(
    state: &mut FlowState,
    location: &OwnerLocation,
    conditional: bool,
) -> Result<(), String> {
    if let Some(owner) = state.locations.remove(location) {
        if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
            return Err(format!("Drop de {location:?} con préstamos activos"));
        }
        state.states.insert(owner, OwnerState::Destroyed);
        transfer_descendants(state, location, OwnerState::Destroyed);
    } else if let Some(owner) = state.transit.remove(location) {
        state.states.insert(owner, OwnerState::Destroyed);
        transfer_descendants(state, location, OwnerState::Destroyed);
    } else {
        let has_children = state
            .locations
            .keys()
            .chain(state.transit.keys())
            .any(|candidate| is_descendant(candidate, location));
        if has_children {
            transfer_descendants(state, location, OwnerState::Destroyed);
        } else if !conditional {
            return Err(format!("Drop de propietario inexistente en {location:?}"));
        }
    }
    Ok(())
}

// El intérprete recibe los cuatro dominios verificados que necesita para resolver identidades.
#[allow(clippy::too_many_arguments)]
fn apply_action(
    function: &OwnerFunction,
    block: u32,
    action: &OwnerAction,
    state: &mut FlowState,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    tracked_locations: &BTreeSet<OwnerLocation>,
    tracked_loans: &BTreeSet<LoanId>,
    temporary_values: &[(ValueId, LocalId)],
    identities: &mut OwnerIdentityRegistry,
) -> Result<(), String> {
    match action {
        OwnerAction::Init { place, owner } => {
            // El CFG verificado ya demostró que este slot está limpio. Un Phi
            // MaybeValid puede ser el residuo de una generación anterior del
            // mismo temporal en un bucle; no representa el nuevo valor.
            let location = location_for_place(place);
            if let Some(existing) = state
                .locations
                .get(&location)
                .or_else(|| state.transit.get(&location))
                .copied()
            {
                if existing.kind == OwnerIdentityKind::Phi {
                    // Init es un evento validado por el CFG: el slot anterior
                    // ya fue movido o destruido antes de esta nueva generación.
                    state.locations.remove(&location);
                    state.transit.remove(&location);
                    state.states.insert(existing, OwnerState::Moved);
                    transfer_descendants(state, &location, OwnerState::Moved);
                }
            }
            // Init inicializa el almacenamiento local, no el valor SSA que
            // puede materializarse a continuación en la misma ubicación.
            match state.states.get(owner) {
                None | Some(OwnerState::Uninitialized) => {
                    state.states.insert(*owner, OwnerState::Uninitialized);
                }
                Some(
                    OwnerState::Moved
                    | OwnerState::Destroyed
                    | OwnerState::Transferred
                    | OwnerState::Returned
                    | OwnerState::MaybeValid,
                ) => {
                    state.states.insert(*owner, OwnerState::Uninitialized);
                }
                Some(other) => {
                    return Err(format!(
                        "Init reutiliza identidad de almacenamiento en estado {other:?}"
                    ))
                }
            }
        }
        OwnerAction::AcquireParameter { owner, local } => {
            if state
                .locations
                .insert(OwnerLocation::Local(*local), *owner)
                .is_some()
            {
                return Err(format!("el parámetro own {local:?} ya tiene propietario"));
            }
            state.states.insert(*owner, OwnerState::Valid);
        }
        OwnerAction::Materialize {
            owner, location, ..
        } => {
            // Un Phi ya representa la identidad dinámica del valor que ocupa
            // este slot tras una unión o una iteración; no lo reemplazamos por
            // la identidad estática de la expresión que reutiliza el temporal.
            if state
                .locations
                .get(location)
                .or_else(|| state.transit.get(location))
                .is_some_and(|existing| existing.kind == OwnerIdentityKind::Phi)
            {
                return Ok(());
            }
            let origin = definitions.get(owner).map(|definition| &definition.origin);
            match state.states.get(owner).copied() {
                Some(OwnerState::Valid | OwnerState::InTransit) => {
                    if state.locations.get(location) == Some(owner)
                        || state.transit.get(location) == Some(owner)
                    {
                        return Ok(());
                    }
                    if let Some(actual) = state.locations.iter().find_map(|(actual, existing)| {
                        (*existing == *owner).then_some(actual.clone())
                    }) {
                        if state.locations.contains_key(location)
                            || state.transit.contains_key(location)
                        {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                        state.locations.remove(&actual);
                        rebase_descendants(state, &actual, location)?;
                        state.locations.insert(location.clone(), *owner);
                    } else if let Some(actual) =
                        state.transit.iter().find_map(|(actual, existing)| {
                            (*existing == *owner).then_some(actual.clone())
                        })
                    {
                        if state.locations.contains_key(location)
                            || state.transit.contains_key(location)
                        {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                        state.transit.remove(&actual);
                        rebase_descendants(state, &actual, location)?;
                        state.locations.insert(location.clone(), *owner);
                        state.states.insert(*owner, OwnerState::Valid);
                    } else {
                        if !matches!(origin, Some(OwnerOrigin::SsaValue { .. })) {
                            return Err(format!(
                                "identidad {owner:?} válida sin ubicación verificable"
                            ));
                        }
                        if state.locations.contains_key(location)
                            || state.transit.contains_key(location)
                        {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                        state.locations.insert(location.clone(), *owner);
                        state.states.insert(*owner, OwnerState::Valid);
                    }
                }
                Some(OwnerState::MaybeValid)
                    if matches!(origin, Some(OwnerOrigin::SsaValue { .. })) =>
                {
                    if let Some(existing) = state
                        .locations
                        .get(location)
                        .or_else(|| state.transit.get(location))
                    {
                        if existing != owner {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                    } else {
                        state.locations.insert(location.clone(), *owner);
                    }
                    state.states.insert(*owner, OwnerState::Valid);
                }
                Some(OwnerState::MaybeValid) => {}
                Some(OwnerState::Uninitialized)
                    if matches!(origin, Some(OwnerOrigin::SsaValue { .. })) =>
                {
                    if let Some(existing) = state
                        .locations
                        .get(location)
                        .or_else(|| state.transit.get(location))
                    {
                        if existing != owner {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                    } else {
                        state.locations.insert(location.clone(), *owner);
                    }
                    state.states.insert(*owner, OwnerState::Valid);
                }
                Some(other) => {
                    return Err(format!(
                        "identidad {owner:?} materializada en estado {other:?}"
                    ))
                }
                None => {
                    if state.locations.contains_key(location)
                        || state.transit.contains_key(location)
                    {
                        return Err(format!(
                            "materialización sobrescribe propietario vivo en {location:?}"
                        ));
                    }
                    state.locations.insert(location.clone(), *owner);
                    state.states.insert(*owner, OwnerState::Valid);
                }
            }
        }
        OwnerAction::Read { place } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            let owner = state
                .locations
                .get(&location)
                .ok_or_else(|| format!("lectura de un lugar sin propietario: {location:?}"))?;
            if !matches!(
                state.states.get(owner),
                Some(OwnerState::Valid | OwnerState::BorrowedShared | OwnerState::BorrowedMutable)
            ) {
                return Err(format!(
                    "lectura de propietario {owner:?} en estado no válido"
                ));
            }
        }
        OwnerAction::Move { place } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            let owner = take_owner_with_definitions(
                state, &location, definitions, temporary_values,
            ).map_err(|error| {
                let candidates: Vec<_> = definitions.values()
                    .filter(|definition| definition.location == location)
                    .map(|definition| (
                        definition.id,
                        definition.origin.clone(),
                        state.states.get(&definition.id).copied(),
                    ))
                    .collect();
                format!("movimiento sin propietario en {location:?}: {error}; candidatos={candidates:?}")
            })?;
            if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
                return Err(format!("movimiento de {owner:?} con préstamos activos"));
            }
            state.states.insert(owner, OwnerState::InTransit);
            state.transit.insert(location.clone(), owner);
            let parent = match &location {
                OwnerLocation::Field { base, .. }
                | OwnerLocation::VariantField { base, .. }
                | OwnerLocation::GenericPayload { base, .. }
                | OwnerLocation::DynamicPayload { base, .. }
                | OwnerLocation::DynamicIndex { base } => Some((**base).clone()),
                _ => None,
            };
            if let Some(parent_location) = parent {
                if let Some(parent_owner) = state.locations.get(&parent_location).copied() {
                    state
                        .states
                        .insert(parent_owner, OwnerState::PartiallyMoved);
                }
            }
        }
        OwnerAction::AssumeVariant {
            place,
            variant,
            payloads,
        } => {
            let base = location_for_place(place);
            refine_owner_on_variant_branch(state, &base);
            let parent = *state.locations.get(&base).ok_or_else(|| {
                format!("no existe propietario del enum en {base:?} para variante {variant}")
            })?;
            for (index, ty) in payloads {
                if !ty.is_resource() {
                    continue;
                }
                let location = OwnerLocation::VariantField {
                    base: Box::new(base.clone()),
                    variant: variant.clone(),
                    index: *index,
                };
                if let Some(existing) = state.locations.get(&location).copied() {
                    identities.verify_type(existing, ty)?;
                    continue;
                }
                let owner = identities.projection(parent, variant, *index, ty)?;
                if state.states.contains_key(&owner) {
                    continue;
                }
                state.locations.insert(location, owner);
                state.states.insert(owner, OwnerState::Valid);
            }
        }
        OwnerAction::Borrow {
            place,
            loan,
            mutable,
        } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            if !state.locations.contains_key(&location) {
                if let Some(definition) = definitions.values().find(|definition| {
                    definition.location == location
                        && !matches!(
                            state.states.get(&definition.id),
                            Some(
                                OwnerState::Moved
                                    | OwnerState::Destroyed
                                    | OwnerState::Transferred
                                    | OwnerState::Returned
                                    | OwnerState::InTransit
                            )
                        )
                }) {
                    state.locations.insert(location.clone(), definition.id);
                    state.states.insert(definition.id, OwnerState::Valid);
                }
            }
            let owner = *state
                .locations
                .get(&location)
                .ok_or_else(|| format!("préstamo de un lugar sin propietario: {location:?}"))?;
            if state
                .loans
                .values()
                .any(|(other, other_mut)| *other == owner && (*mutable || *other_mut))
            {
                return Err(format!("préstamo incompatible del propietario {owner:?}"));
            }
            state.loans.insert(*loan, (owner, *mutable));
            state.states.insert(
                owner,
                if *mutable {
                    OwnerState::BorrowedMutable
                } else {
                    OwnerState::BorrowedShared
                },
            );
        }
        OwnerAction::EndBorrow { loan, conditional } => {
            if !tracked_loans.contains(loan) {
                return Ok(());
            }
            if let Some((owner, _)) = state.loans.remove(loan) {
                let still_borrowed = state.loans.values().any(|(other, _)| *other == owner);
                if !still_borrowed {
                    state.states.insert(owner, OwnerState::Valid);
                }
            } else if !conditional {
                return Err(format!("fin de préstamo inexistente {loan:?}"));
            }
        }
        OwnerAction::Drop { place, conditional } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            drop_location(state, &location, *conditional)?;
        }
        OwnerAction::DropLocation {
            location,
            conditional,
        } => {
            drop_location(state, location, *conditional)?;
        }
        OwnerAction::Bind {
            source,
            destination,
        } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("Bind {source:?} -> {destination:?}: {error}"))?;
            if state.locations.contains_key(destination) {
                return Err(format!(
                    "Bind sobrescribe propietario vivo en {destination:?}"
                ));
            }
            rebase_descendants(state, source, destination)?;
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
        }
        OwnerAction::Replace {
            source,
            destination,
        } => {
            if source == destination {
                return Ok(());
            }
            let owner =
                take_owner_with_definitions(state, source, definitions, temporary_values)
                    .map_err(|error| format!("Replace {source:?} -> {destination:?}: {error}"))?;
            if state.locations.contains_key(destination) {
                drop_location(state, destination, false)
                    .map_err(|error| format!("Replace no pudo destruir el propietario anterior de {destination:?}: {error}"))?;
            }
            if state.locations.contains_key(destination) {
                return Err(format!(
                    "Replace dejó vivo el propietario anterior de {destination:?}"
                ));
            }
            rebase_descendants(state, source, destination)?;
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
        }
        OwnerAction::TransferCall { source, .. } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("TransferCall {source:?}: {error}"))?;
            transfer_descendants(state, source, OwnerState::Transferred);
            state.states.insert(owner, OwnerState::Transferred);
        }
        OwnerAction::Return { source, .. } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("Return {source:?}: {error}"))?;
            transfer_descendants(state, source, OwnerState::Returned);
            state.states.insert(owner, OwnerState::Returned);
        }
        OwnerAction::Propagate { source, .. } => {
            refine_owner_on_variant_branch(state, source);
            if state.locations.contains_key(source) || state.transit.contains_key(source) {
                let owner =
                    take_owner_with_definitions(state, source, definitions, temporary_values)
                        .map_err(|error| format!("Propagate {source:?}: {error}"))?;
                transfer_descendants(state, source, OwnerState::Returned);
                state.states.insert(owner, OwnerState::Returned);
            } else {
                let has_payload = state
                    .locations
                    .keys()
                    .chain(state.transit.keys())
                    .any(|location| is_descendant(location, source));
                if has_payload {
                    transfer_descendants(state, source, OwnerState::Returned);
                }
            }
        }
        OwnerAction::UnwrapTry {
            source,
            result,
            payload_type,
        } => {
            refine_owner_on_variant_branch(state, source);
            let parent = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("UnwrapTry {source:?}: {error}"))?;
            let payload_location = OwnerLocation::VariantField {
                base: Box::new(source.clone()),
                variant: "Ok".into(),
                index: 0,
            };
            let payload_owner = state
                .locations
                .remove(&payload_location)
                .or_else(|| state.transit.remove(&payload_location));
            if payload_type.is_resource() {
                let payload_owner = match payload_owner {
                    Some(owner) => {
                        identities.verify_type(owner, payload_type)?;
                        owner
                    }
                    None => identities.projection(parent, "Ok", 0, payload_type)?,
                };
                if state.locations.contains_key(result) {
                    return Err(format!("UnwrapTry sobrescribe propietario en {result:?}"));
                }
                rebase_descendants(state, &payload_location, result)?;
                state.locations.insert(result.clone(), payload_owner);
                state.states.insert(payload_owner, OwnerState::Valid);
            } else if let Some(payload_owner) = payload_owner {
                state.states.insert(payload_owner, OwnerState::Destroyed);
                transfer_descendants(state, &payload_location, OwnerState::Destroyed);
            }
            state.states.insert(parent, OwnerState::Destroyed);
            transfer_descendants(state, source, OwnerState::Destroyed);
        }
        OwnerAction::StoreField {
            source,
            destination,
        } => {
            if let Some(existing) = state
                .locations
                .get(destination)
                .copied()
                .or_else(|| state.transit.get(destination).copied())
            {
                let source_still_owns = state
                    .locations
                    .get(source)
                    .copied()
                    .or_else(|| state.transit.get(source).copied())
                    == Some(existing);
                let same_transfer = definitions
                    .get(&existing)
                    .is_some_and(|definition| definition.location == *source);
                if !source_still_owns && (same_transfer || existing.kind == OwnerIdentityKind::Phi)
                {
                    // El worklist puede volver a evaluar el mismo bloque con
                    // el estado de una iteración anterior. Un Phi en el mismo
                    // slot representa la transferencia ya fusionada.
                    return Ok(());
                }
                return Err(format!(
                    "almacenamiento en campo sobrescribe propietario vivo {destination:?}"
                ));
            }
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| {
                format!("StoreField {source:?} -> {destination:?}: {error}")
            })?;
            rebase_descendants(state, source, destination)?;
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
        }
        OwnerAction::Wrap {
            source,
            wrapper,
            variant,
            field_index,
        } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("Wrap {source:?}: {error}"))?;
            let base = definitions
                .values()
                .find(|definition| definition.origin == (OwnerOrigin::SsaValue { value: *wrapper }))
                .map(|definition| definition.location.clone())
                .ok_or_else(|| {
                    format!(
                        "wrapper ValueId {} no tiene identidad propietaria",
                        wrapper.0
                    )
                })?;
            let destination = OwnerLocation::VariantField {
                base: Box::new(base),
                variant: variant.clone(),
                index: *field_index,
            };
            if state.locations.contains_key(&destination) {
                return Err(format!(
                    "payload de variante ya contiene propietario en {destination:?}"
                ));
            }
            rebase_descendants(state, source, &destination)?;
            state.locations.insert(destination, owner);
            state.states.insert(owner, OwnerState::Valid);
        }
    }
    let _ = (function, block);
    Ok(())
}

pub fn lower_function_for_resource(
    function: &FrontendFunction,
    function_index: u32,
    layouts: &[FrontendTypeLayout],
    external_calls: &[String],
) -> Result<OwnerFunction, String> {
    lower_function(function, function_index, layouts, external_calls)
}

fn expected_identity_kind(origin: &OwnerOrigin) -> OwnerIdentityKind {
    match origin {
        OwnerOrigin::OwnParameter { .. } => OwnerIdentityKind::Parameter,
        OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. } => OwnerIdentityKind::SsaValue,
        OwnerOrigin::VariantPayload { .. } | OwnerOrigin::GenericPayload { .. } => {
            OwnerIdentityKind::Projection
        }
        OwnerOrigin::LocalStorage { .. } => OwnerIdentityKind::LocalStorage,
    }
}

pub fn verify_function_model(owner_function: &OwnerFunction) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut definitions = BTreeMap::new();
    let mut next_ssa_identity = 0u32;
    let mut next_local_storage_identity = 0u32;
    let mut next_projection_identity = 0u32;
    for definition in &owner_function.definitions {
        if definition.id.function != owner_function.function_index || !ids.insert(definition.id) {
            return Err("identidad de propietario duplicada o perteneciente a otra función".into());
        }
        if !definition.ty.is_resource() {
            return Err(format!(
                "propietario {} asociado a tipo no propietario {:?}",
                definition.id.index, definition.ty
            ));
        }
        let expected_kind = expected_identity_kind(&definition.origin);
        if definition.id.kind != expected_kind {
            return Err(format!(
                "identidad {:?} no coincide con la categoría {:?} de su origen",
                definition.id, definition.origin
            ));
        }
        match &definition.origin {
            OwnerOrigin::OwnParameter { local } => {
                let expected_index = owner_function
                    .parameters
                    .iter()
                    .position(|(parameter, _, _)| parameter == local)
                    .and_then(|index| u32::try_from(index).ok())
                    .ok_or_else(|| format!("parámetro propietario {local:?} no está declarado"))?;
                if definition.id.index != expected_index {
                    return Err(format!(
                        "identidad de parámetro {:?} no corresponde a su posición {expected_index}",
                        definition.id
                    ));
                }
            }
            OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. } => {
                if definition.id.index != next_ssa_identity {
                    return Err(format!("identidad SSA {:?} no es determinista; se esperaba índice {next_ssa_identity}", definition.id));
                }
                next_ssa_identity = next_ssa_identity
                    .checked_add(1)
                    .ok_or_else(|| "se agotaron las identidades SSA de la función".to_string())?;
            }
            OwnerOrigin::LocalStorage { .. } => {
                if definition.id.index != next_local_storage_identity {
                    return Err(format!("identidad de almacenamiento {:?} no es determinista; se esperaba índice {next_local_storage_identity}", definition.id));
                }
                next_local_storage_identity =
                    next_local_storage_identity.checked_add(1).ok_or_else(|| {
                        "se agotaron las identidades de almacenamiento local".to_string()
                    })?;
            }
            OwnerOrigin::VariantPayload { parent, .. }
            | OwnerOrigin::GenericPayload { parent, .. } => {
                if definition.id.index != next_projection_identity {
                    return Err(format!("identidad Projection {:?} no es determinista; se esperaba índice {next_projection_identity}", definition.id));
                }
                next_projection_identity =
                    next_projection_identity.checked_add(1).ok_or_else(|| {
                        "se agotaron las identidades Projection de la función".to_string()
                    })?;
                let binding = owner_function
                    .value_bindings
                    .iter()
                    .find(|binding| binding.value == *parent)
                    .ok_or_else(|| {
                        format!(
                            "proyección {:?} no tiene binding para su padre ValueId {}",
                            definition.id, parent.0
                        )
                    })?;
                let parent_owner = match binding.owner {
                    Some(owner) => owner,
                    None => {
                        let matches: Vec<_> = owner_function
                            .definitions
                            .iter()
                            .filter(|candidate| candidate.location == binding.location)
                            .map(|candidate| candidate.id)
                            .collect();
                        match matches.as_slice() {
                            [owner] => *owner,
                            [] => {
                                return Err(format!(
                                "proyección {:?} no resuelve la identidad propietaria de su padre",
                                definition.id
                            ))
                            }
                            _ => {
                                return Err(format!(
                                    "proyección {:?} tiene padre ambiguo en {:?}",
                                    definition.id, binding.location
                                ))
                            }
                        }
                    }
                };
                let parent_definition = owner_function
                    .definitions
                    .iter()
                    .find(|candidate| candidate.id == parent_owner)
                    .ok_or_else(|| {
                        format!(
                            "proyección {:?} refiere padre no declarado {parent_owner:?}",
                            definition.id
                        )
                    })?;
                if !parent_definition.ty.is_resource()
                    || parent_definition.id.function != owner_function.function_index
                {
                    return Err(format!(
                        "proyección {:?} tiene padre inválido {parent_owner:?}",
                        definition.id
                    ));
                }
            }
        }
        definitions.insert(definition.id, definition.clone());
    }
    if owner_function.blocks.is_empty()
        || owner_function.entry as usize >= owner_function.blocks.len()
    {
        return Err("bloque de entrada del modelo de propietarios inexistente".into());
    }
    for (index, block) in owner_function.blocks.iter().enumerate() {
        if block.id as usize != index {
            return Err("bloques del modelo de propietarios fuera de orden".into());
        }
    }
    let mut identities = OwnerIdentityRegistry::from_definitions(&owner_function.definitions)?;
    let mut bound_values = BTreeSet::new();
    for binding in &owner_function.value_bindings {
        if !binding.ty.is_resource() || !bound_values.insert(binding.value) {
            return Err(format!(
                "binding SSA propietario duplicado o no propietario para ValueId {}",
                binding.value.0
            ));
        }
        match binding.owner {
            Some(owner) => {
                let definition = definitions.get(&owner).ok_or_else(|| {
                    format!(
                        "ValueId {} refiere propietario no declarado {owner:?}",
                        binding.value.0
                    )
                })?;
                let origin_value = match &definition.origin {
                    OwnerOrigin::SsaValue { value } | OwnerOrigin::Field { value, .. } => {
                        Some(*value)
                    }
                    _ => None,
                };
                if origin_value != Some(binding.value)
                    || definition.ty != binding.ty
                    || definition.location != binding.location
                {
                    return Err(format!(
                        "binding SSA inconsistente para ValueId {}",
                        binding.value.0
                    ));
                }
            }
            None if !matches!(&binding.location, OwnerLocation::Local(_)) => {
                return Err(format!(
                    "ValueId {} sin identidad directa no referencia un local",
                    binding.value.0
                ));
            }
            None if !owner_function.tracked_locations.contains(&binding.location) => {
                return Err(format!(
                    "ValueId {} referencia ubicación propietaria no registrada",
                    binding.value.0
                ));
            }
            None => {}
        }
    }
    for definition in definitions.values().filter(|definition| {
        matches!(
            &definition.origin,
            OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. }
        )
    }) {
        if !owner_function
            .value_bindings
            .iter()
            .any(|binding| binding.owner == Some(definition.id))
        {
            return Err(format!(
                "propietario SSA {:?} no está asociado a un ValueId",
                definition.id
            ));
        }
    }
    let tracked_locations: BTreeSet<_> = owner_function.tracked_locations.iter().cloned().collect();
    let tracked_loans: BTreeSet<_> = owner_function.tracked_loans.iter().copied().collect();
    let max_iterations = owner_function
        .blocks
        .len()
        .checked_mul(64)
        .ok_or_else(|| {
            "CFG demasiado grande para verificar identidades de propietarios".to_string()
        })?
        .max(64);
    let mut incoming: BTreeMap<u32, FlowState> = BTreeMap::new();
    incoming.insert(owner_function.entry, FlowState::default());
    let mut queue = VecDeque::from([owner_function.entry]);
    let mut reported_joins = BTreeSet::new();
    let mut iterations = 0usize;
    let mut errors = Vec::new();

    while let Some(block_id) = queue.pop_front() {
        iterations += 1;
        if iterations > max_iterations {
            errors.push(format!(
                "el análisis de propietarios no converge en bloque {block_id}; se rechaza el CFG"
            ));
            break;
        }
        let Some(block) = owner_function.blocks.get(block_id as usize) else {
            errors.push(format!("bloque de propietarios inexistente: {block_id}"));
            continue;
        };
        let mut state = incoming.get(&block_id).cloned().unwrap_or_default();
        for action in &block.actions {
            if let Err(message) = apply_action(
                owner_function,
                block_id,
                action,
                &mut state,
                &definitions,
                &tracked_locations,
                &tracked_loans,
                &owner_function.temporary_values,
                &mut identities,
            ) {
                errors.push(format!("bloque {block_id}: {message}"));
            }
        }
        if let Err(message) = identities.verify_known_types(&state, owner_function.function_index) {
            errors.push(format!("bloque {block_id}: {message}"));
        }
        if matches!(
            block.terminator,
            OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable
        ) {
            if !state.transit.is_empty() {
                errors.push(format!("bloque {block_id}: la función termina con propietarios en tránsito sin transferir ni retornar: {:?}", state.transit));
            }
            if !state.loans.is_empty() {
                errors.push(format!(
                    "bloque {block_id}: la función termina con préstamos activos"
                ));
            }
            let live: Vec<_> = state
                .locations
                .iter()
                .filter(|(_, owner)| {
                    matches!(
                        state.states.get(owner),
                        Some(
                            OwnerState::Valid
                                | OwnerState::BorrowedShared
                                | OwnerState::BorrowedMutable
                                | OwnerState::PartiallyMoved
                                | OwnerState::MaybeValid
                        )
                    )
                })
                .map(|(location, owner)| {
                    (location.clone(), *owner, state.states.get(owner).copied())
                })
                .collect();
            if !live.is_empty() {
                errors.push(format!("bloque {block_id}: propietarios vivos sin Drop, transferencia o retorno: {live:?}"));
            }
        }
        for successor in successors(&block.terminator) {
            if successor as usize >= owner_function.blocks.len() {
                errors.push(format!(
                    "bloque {block_id}: arista hacia bloque inexistente {successor}"
                ));
                continue;
            }
            match incoming.get(&successor) {
                None => {
                    incoming.insert(successor, state.clone());
                    queue.push_back(successor);
                }
                Some(previous) => match join_states(
                    previous,
                    &state,
                    owner_function.function_index,
                    successor,
                    &mut identities,
                ) {
                    Ok(joined) if &joined != previous => {
                        incoming.insert(successor, joined);
                        queue.push_back(successor);
                    }
                    Ok(_) => {}
                    Err(message) => {
                        if reported_joins.insert(successor) {
                            errors.push(format!("bloque {successor}: {message}"));
                        }
                    }
                },
            }
        }
    }

    for block in &owner_function.blocks {
        for action in &block.actions {
            let referenced = match action {
                OwnerAction::AcquireParameter { owner, .. } => Some(*owner),
                OwnerAction::Materialize { owner, .. } => Some(*owner),
                _ => None,
            };
            if referenced.is_some_and(|id| !definitions.contains_key(&id)) {
                errors.push(format!(
                    "bloque {}: acción refiere identidad de propietario no declarada: {:?}",
                    block.id, referenced
                ));
            }
            if let OwnerAction::Return { value, .. } = action {
                if !owner_function.return_type.is_resource() {
                    errors.push(format!(
                        "bloque {}: retorna propietario ValueId {} desde función no propietaria",
                        block.id, value.0
                    ));
                }
            }
        }
    }
    for state in incoming.values() {
        if let Err(message) = identities.verify_known_types(state, owner_function.function_index) {
            errors.push(message);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

pub fn verify_module(models: &[OwnerFunction]) -> Result<(), Vec<OwnerModelError>> {
    let mut errors = Vec::new();
    let by_name: BTreeMap<_, _> = models
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect();
    let mut function_indices = BTreeSet::new();
    let mut function_names = BTreeSet::new();
    for function in models {
        if !function_names.insert(function.name.as_str()) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message: "nombre de función duplicado en el modelo de propietarios".into(),
            });
        }
        if !function_indices.insert(function.function_index) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message: format!(
                    "índice de función duplicado en el espacio de identidades: {}",
                    function.function_index
                ),
            });
        }
        if let Err(message) = verify_function_model(function) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message,
            });
        }
        for block in &function.blocks {
            for action in &block.actions {
                if let OwnerAction::TransferCall {
                    callee,
                    parameter_index,
                    argument_type,
                    call,
                    ..
                } = action
                {
                    if let Some(target) = by_name.get(callee.as_str()) {
                        if let Some(result_definition) =
                            function.definitions.iter().find(|definition| {
                                definition.origin == (OwnerOrigin::SsaValue { value: *call })
                            })
                        {
                            if target.return_type.is_resource()
                                && target.return_type != result_definition.ty
                            {
                                errors.push(OwnerModelError {
                                    function: function.name.clone(),
                                    block: Some(block.id),
                                    message: format!(
                                        "retorno de {callee} incompatible: {:?} != {:?}",
                                        target.return_type, result_definition.ty
                                    ),
                                });
                            }
                        }
                        match parameter_index {
                            Some(index) => {
                                match target.parameters.get(*index as usize) {
                                    Some((_, ParamMode::Own, target_type)) if target_type == argument_type => {}
                                    Some((_, mode, target_type)) => errors.push(OwnerModelError {
                                        function: function.name.clone(), block: Some(block.id),
                                        message: format!("transferencia own a {callee} parámetro {index} incompatible: modo {mode:?}, tipo destino {target_type:?}, tipo origen {argument_type:?}"),
                                    }),
                                    None => errors.push(OwnerModelError {
                                        function: function.name.clone(), block: Some(block.id),
                                        message: format!("transferencia own a {callee} refiere parámetro inexistente {index}"),
                                    }),
                                }
                            }
                            None => {
                                if !target.parameters.iter().any(|(_, mode, ty)| *mode == ParamMode::Own && ty == argument_type) {
                                    errors.push(OwnerModelError {
                                        function: function.name.clone(), block: Some(block.id),
                                        message: format!("transferencia own del receptor a {callee} sin parámetro own compatible"),
                                    });
                                }
                            }
                        }
                    } else if !function
                        .external_calls
                        .iter()
                        .any(|external| external == callee)
                        && !callee.starts_with("method::")
                        && !callee.starts_with("List::")
                        && !callee.starts_with("Map::")
                        && !callee.starts_with("Shared::")
                        && !callee.starts_with("Weak::")
                        && !callee.chars().next().is_some_and(char::is_uppercase)
                    {
                        errors.push(OwnerModelError {
                            function: function.name.clone(), block: Some(block.id),
                            message: format!("transferencia de propietario a destino no resuelto {callee}; falta contrato de llamada"),
                        });
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub fn verify(module: &OwnerModule) -> Result<(), Vec<OwnerModelError>> {
    let mut errors = Vec::new();
    let mut names = BTreeSet::new();
    for function in &module.functions {
        if !names.insert(function.name.clone()) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message: "función duplicada en OwnerModel".into(),
            });
        }
    }
    if let Err(mut module_errors) = verify_module(&module.functions) {
        errors.append(&mut module_errors);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(function: u32, index: u32) -> OwnerId {
        OwnerId {
            function,
            index,
            kind: OwnerIdentityKind::SsaValue,
        }
    }

    fn projection_model(index: u32) -> OwnerFunction {
        let parent = owner(0, 0);
        let parent_location = OwnerLocation::Local(LocalId(0));
        OwnerFunction {
            name: "projection".into(),
            function_index: 0,
            return_type: Type::Unit,
            parameters: Vec::new(),
            temporary_values: Vec::new(),
            value_bindings: vec![OwnerValueBinding {
                value: ValueId(0),
                ty: Type::String,
                location: parent_location.clone(),
                owner: Some(parent),
            }],
            definitions: vec![
                OwnerDefinition {
                    id: parent,
                    ty: Type::String,
                    origin: OwnerOrigin::SsaValue { value: ValueId(0) },
                    location: parent_location.clone(),
                },
                OwnerDefinition {
                    id: OwnerId {
                        function: 0,
                        index,
                        kind: OwnerIdentityKind::Projection,
                    },
                    ty: Type::String,
                    origin: OwnerOrigin::GenericPayload {
                        parent: ValueId(0),
                        index: 0,
                    },
                    location: OwnerLocation::GenericPayload {
                        base: Box::new(parent_location.clone()),
                        index: 0,
                    },
                },
            ],
            tracked_locations: vec![parent_location],
            tracked_loans: Vec::new(),
            external_calls: Vec::new(),
            blocks: vec![OwnerBlock {
                id: 0,
                actions: Vec::new(),
                terminator: OwnershipTerminator::Return(None),
            }],
            entry: 0,
        }
    }

    #[test]
    fn projection_definitions_require_parent_binding_and_deterministic_indices() {
        assert!(verify_function_model(&projection_model(0)).is_ok());
        let error = verify_function_model(&projection_model(1)).unwrap_err();
        assert!(
            error.contains("Projection") && error.contains("determinista"),
            "{error}"
        );

        let mut ambiguous = projection_model(0);
        let parent_location = OwnerLocation::Local(LocalId(0));
        let second = owner(0, 1);
        ambiguous.value_bindings[0].owner = None;
        ambiguous.value_bindings.push(OwnerValueBinding {
            value: ValueId(1),
            ty: Type::String,
            location: parent_location.clone(),
            owner: Some(second),
        });
        ambiguous.definitions.insert(
            1,
            OwnerDefinition {
                id: second,
                ty: Type::String,
                origin: OwnerOrigin::SsaValue { value: ValueId(1) },
                location: parent_location,
            },
        );
        let error = verify_function_model(&ambiguous).unwrap_err();
        assert!(error.contains("padre ambiguo"), "{error}");
    }

    #[test]
    fn phi_and_active_states_reject_cross_function_owner_ids() {
        let location = OwnerLocation::Local(LocalId(9));
        let local = owner(0, 10);
        let foreign = OwnerId {
            function: 1,
            index: 11,
            kind: OwnerIdentityKind::SsaValue,
        };
        let mut identities = OwnerIdentityRegistry::default();
        identities.types.insert(local, Type::String);
        identities.types.insert(foreign, Type::String);
        assert!(identities
            .phi(0, 2, &location, [Some(local), Some(foreign)])
            .is_err());

        let mut state = FlowState::default();
        state.states.insert(foreign, OwnerState::Valid);
        assert!(identities.verify_known_types(&state, 0).is_err());
    }

    #[test]
    fn location_indices_fail_closed_and_dynamic_indices_are_distinct() {
        assert_eq!(checked_payload_index(3, 2, 1, "map value").unwrap(), 7);
        assert!(checked_payload_index(usize::MAX, 2, 1, "map value").is_err());
        if usize::BITS > 32 {
            assert!(checked_index(usize::MAX, "list element").is_err());
        } else {
            assert_eq!(checked_index(usize::MAX, "list element").unwrap(), u32::MAX);
        }

        let base = OwnerLocation::Local(LocalId(1));
        let dynamic_index = OwnerLocation::DynamicIndex {
            base: Box::new(base.clone()),
        };
        let max_payload = OwnerLocation::GenericPayload {
            base: Box::new(base.clone()),
            index: u32::MAX,
        };
        let first_call_payload = OwnerLocation::DynamicPayload {
            base: Box::new(base.clone()),
            operation: ValueId(10),
            index: 0,
        };
        let second_call_payload = OwnerLocation::DynamicPayload {
            base: Box::new(base),
            operation: ValueId(11),
            index: 0,
        };
        assert_ne!(dynamic_index, max_payload);
        assert_ne!(first_call_payload, second_call_payload);
    }

    #[test]
    fn verifier_rejects_owner_ids_with_wrong_category_or_non_deterministic_index() {
        let verify_bad_definition = |id: OwnerId| {
            let function = OwnerFunction {
                name: "invalid_identity".into(),
                function_index: 0,
                return_type: Type::Unit,
                parameters: Vec::new(),
                temporary_values: Vec::new(),
                value_bindings: Vec::new(),
                definitions: vec![OwnerDefinition {
                    id,
                    ty: Type::String,
                    origin: OwnerOrigin::SsaValue { value: ValueId(0) },
                    location: OwnerLocation::Temporary(ValueId(0)),
                }],
                tracked_locations: vec![OwnerLocation::Temporary(ValueId(0))],
                tracked_loans: Vec::new(),
                external_calls: Vec::new(),
                blocks: vec![OwnerBlock {
                    id: 0,
                    actions: Vec::new(),
                    terminator: OwnershipTerminator::Unreachable,
                }],
                entry: 0,
            };
            verify_function_model(&function)
        };
        let wrong_category = OwnerId {
            function: 0,
            index: 0,
            kind: OwnerIdentityKind::Parameter,
        };
        let unstable_index = OwnerId {
            function: 0,
            index: 9,
            kind: OwnerIdentityKind::SsaValue,
        };
        assert!(verify_bad_definition(wrong_category)
            .unwrap_err()
            .contains("categoría"));
        assert!(verify_bad_definition(unstable_index)
            .unwrap_err()
            .contains("determinista"));
    }

    #[test]
    fn owner_definition_registry_rejects_duplicate_logical_ids() {
        let id = owner(0, 3);
        let first = OwnerDefinition {
            id,
            ty: Type::String,
            origin: OwnerOrigin::SsaValue { value: ValueId(1) },
            location: OwnerLocation::Temporary(ValueId(1)),
        };
        let duplicate = OwnerDefinition {
            id,
            ty: Type::String,
            origin: OwnerOrigin::SsaValue { value: ValueId(2) },
            location: OwnerLocation::Temporary(ValueId(2)),
        };
        assert!(OwnerIdentityRegistry::from_definitions(&[first, duplicate]).is_err());
    }

    #[test]
    fn owner_module_rejects_duplicate_function_identity_namespaces() {
        let function = |name: &str| OwnerFunction {
            name: name.into(),
            function_index: 4,
            return_type: Type::Unit,
            parameters: Vec::new(),
            temporary_values: Vec::new(),
            value_bindings: Vec::new(),
            definitions: Vec::new(),
            tracked_locations: Vec::new(),
            tracked_loans: Vec::new(),
            external_calls: Vec::new(),
            blocks: vec![OwnerBlock {
                id: 0,
                actions: Vec::new(),
                terminator: OwnershipTerminator::Unreachable,
            }],
            entry: 0,
        };
        let errors = verify_module(&[function("first"), function("second")])
            .expect_err("function identity namespace must be unique");
        assert!(errors
            .iter()
            .any(|error| error.message.contains("índice de función duplicado")));

        let duplicate_names = verify_module(&[function("same"), function("same")])
            .expect_err("function names must be unique in the owner model");
        assert!(duplicate_names
            .iter()
            .any(|error| error.message.contains("nombre de función duplicado")));
    }

    #[test]
    fn taking_an_in_transit_owner_rejects_active_loans() {
        let location = OwnerLocation::Local(LocalId(3));
        let id = owner(0, 12);
        let mut state = FlowState::default();
        state.transit.insert(location.clone(), id);
        state.states.insert(id, OwnerState::InTransit);
        state.loans.insert(LoanId(4), (id, false));

        assert!(take_owner(&mut state, &location)
            .unwrap_err()
            .contains("préstamos activos"));
        assert_eq!(state.transit.get(&location), Some(&id));
        assert_eq!(state.states.get(&id), Some(&OwnerState::InTransit));
    }

    #[test]
    fn taking_an_in_transit_owner_rejects_inconsistent_state() {
        let location = OwnerLocation::Local(LocalId(3));
        let id = owner(0, 13);
        let mut state = FlowState::default();
        state.transit.insert(location.clone(), id);
        state.states.insert(id, OwnerState::Valid);

        assert!(take_owner(&mut state, &location)
            .unwrap_err()
            .contains("estado inválido"));
        assert_eq!(state.transit.get(&location), Some(&id));
    }

    #[test]
    fn owner_identity_survives_rebinding_between_locals() {
        let first = OwnerLocation::Local(LocalId(1));
        let second = OwnerLocation::Local(LocalId(9));
        let id = owner(2, 41);
        let mut state = FlowState::default();
        state.locations.insert(first.clone(), id);
        state.states.insert(id, OwnerState::Valid);

        let moved = take_owner(&mut state, &first).expect("move out");
        state.transit.insert(first.clone(), moved);
        let moved = take_owner(&mut state, &first).expect("take in-transit owner");
        state.locations.insert(second.clone(), moved);
        state.states.insert(moved, OwnerState::Valid);

        assert_eq!(state.locations.get(&second), Some(&id));
        assert!(!state.locations.contains_key(&first));
    }

    #[test]
    fn owner_phi_is_stable_and_merges_distinct_branch_values() {
        let location = OwnerLocation::Local(LocalId(3));
        let a = owner(0, 10);
        let b = owner(0, 20);
        let mut left = FlowState::default();
        left.locations.insert(location.clone(), a);
        left.states.insert(a, OwnerState::Valid);
        let mut right = FlowState::default();
        right.locations.insert(location.clone(), b);
        right.states.insert(b, OwnerState::Valid);

        let mut identities = OwnerIdentityRegistry::default();
        identities.types.insert(a, Type::String);
        identities.types.insert(b, Type::String);
        let joined = join_states(&left, &right, 0, 7, &mut identities).expect("valid owner phi");
        let phi = *joined.locations.get(&location).expect("phi location");
        assert_eq!(phi.kind, OwnerIdentityKind::Phi);
        assert_eq!(joined.states.get(&phi), Some(&OwnerState::Valid));
        assert_eq!(identities.types.get(&phi), Some(&Type::String));
        let mut reversed = OwnerIdentityRegistry::default();
        reversed.types.insert(a, Type::String);
        reversed.types.insert(b, Type::String);
        assert_eq!(
            joined,
            join_states(&right, &left, 0, 7, &mut reversed).expect("deterministic phi")
        );
    }

    #[test]
    fn dynamic_identity_allocator_skips_reserved_ids() {
        let reserved = OwnerId {
            function: 0,
            index: 0,
            kind: OwnerIdentityKind::Phi,
        };
        let a = owner(0, 10);
        let b = owner(0, 20);
        let mut identities = OwnerIdentityRegistry::default();
        identities.types.insert(reserved, Type::Bool);
        identities.types.insert(a, Type::String);
        identities.types.insert(b, Type::String);
        let phi = identities
            .phi(0, 5, &OwnerLocation::Local(LocalId(2)), [Some(a), Some(b)])
            .unwrap();
        assert_ne!(phi, reserved);
        assert_eq!(identities.types.get(&phi), Some(&Type::String));
    }

    #[test]
    fn distinct_phi_keys_receive_distinct_collision_free_ids() {
        let first = OwnerLocation::Local(LocalId(3));
        let second = OwnerLocation::Local(LocalId(4));
        let a = owner(0, 10);
        let b = owner(0, 20);
        let mut identities = OwnerIdentityRegistry::default();
        identities.types.insert(a, Type::String);
        identities.types.insert(b, Type::String);

        let first_phi = identities.phi(0, 7, &first, [Some(a), Some(b)]).unwrap();
        let second_phi = identities.phi(0, 7, &second, [Some(a), Some(b)]).unwrap();
        let repeated = identities.phi(0, 7, &first, [Some(a), Some(b)]).unwrap();
        assert_ne!(first_phi, second_phi);
        assert_eq!(first_phi, repeated);
        assert_eq!(identities.types.get(&first_phi), Some(&Type::String));
    }

    #[test]
    fn distinct_projection_keys_receive_distinct_collision_free_ids() {
        let parent = owner(0, 5);
        let other_parent = owner(0, 6);
        let mut identities = OwnerIdentityRegistry::default();
        identities.types.insert(parent, Type::String);
        identities.types.insert(other_parent, Type::String);
        let left = identities
            .projection(parent, "Some", 0, &Type::String)
            .unwrap();
        let right = identities
            .projection(parent, "Some", 1, &Type::String)
            .unwrap();
        let other = identities
            .projection(other_parent, "Some", 0, &Type::String)
            .unwrap();
        let repeated = identities
            .projection(parent, "Some", 0, &Type::String)
            .unwrap();
        assert_ne!(left, right);
        assert_ne!(left, other);
        assert_eq!(left, repeated);
        assert_eq!(identities.types.get(&left), Some(&Type::String));
    }

    #[test]
    fn phi_rejects_incompatible_incoming_owner_types() {
        let location = OwnerLocation::Local(LocalId(8));
        let a = owner(0, 10);
        let b = owner(0, 20);
        let mut identities = OwnerIdentityRegistry::default();
        identities.types.insert(a, Type::String);
        identities.types.insert(
            b,
            Type::Vega {
                head: "List".into(),
                args: vec![Type::String],
                ownership: ValueOwnership::Owned,
            },
        );
        assert!(identities.phi(0, 9, &location, [Some(a), Some(b)]).is_err());
    }

    #[test]
    fn nested_owner_locations_follow_parent_rebinding() {
        let from = OwnerLocation::Local(LocalId(1));
        let to = OwnerLocation::Local(LocalId(2));
        let child = OwnerLocation::Field {
            base: Box::new(from.clone()),
            name: "text".into(),
        };
        let id = owner(0, 5);
        let mut state = FlowState::default();
        state.locations.insert(child, id);
        state.states.insert(id, OwnerState::Valid);

        rebase_descendants(&mut state, &from, &to).expect("rebase child");
        let expected = OwnerLocation::Field {
            base: Box::new(to),
            name: "text".into(),
        };
        assert_eq!(state.locations.get(&expected), Some(&id));
        assert_eq!(state.states.get(&id), Some(&OwnerState::Valid));
    }

    #[test]
    fn reused_temporary_slot_selects_a_fresh_ssa_owner() {
        let location = OwnerLocation::Local(LocalId(4));
        let old = owner(0, 1);
        let fresh = owner(0, 2);
        let mut definitions = BTreeMap::new();
        definitions.insert(
            old,
            OwnerDefinition {
                id: old,
                ty: Type::String,
                origin: OwnerOrigin::SsaValue { value: ValueId(1) },
                location: location.clone(),
            },
        );
        definitions.insert(
            fresh,
            OwnerDefinition {
                id: fresh,
                ty: Type::String,
                origin: OwnerOrigin::SsaValue { value: ValueId(2) },
                location: location.clone(),
            },
        );
        let mut state = FlowState::default();
        state.states.insert(old, OwnerState::Destroyed);

        let selected = take_owner_with_definitions(&mut state, &location, &definitions, &[])
            .expect("next SSA owner in reused slot");
        assert_eq!(selected, fresh);
        assert_eq!(state.states.get(&fresh), Some(&OwnerState::InTransit));
    }

    #[test]
    fn dropping_a_parent_retires_nested_owner_once() {
        let parent = OwnerLocation::Local(LocalId(0));
        let child_location = OwnerLocation::GenericPayload {
            base: Box::new(parent.clone()),
            index: 2,
        };
        let id = owner(0, 8);
        let mut state = FlowState::default();
        state.locations.insert(child_location.clone(), id);
        state.states.insert(id, OwnerState::Valid);

        transfer_descendants(&mut state, &parent, OwnerState::Destroyed);
        assert!(!state.locations.contains_key(&child_location));
        assert_eq!(state.states.get(&id), Some(&OwnerState::Destroyed));
        transfer_descendants(&mut state, &parent, OwnerState::Destroyed);
        assert_eq!(state.states.get(&id), Some(&OwnerState::Destroyed));
    }
}
