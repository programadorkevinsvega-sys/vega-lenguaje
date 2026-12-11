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
use crate::verified_ir::{
    FrontendCallable, FrontendExpressionKind, FrontendFunction, FrontendModule,
    LayoutType, LocalId, ParamMode, Type, ValueId,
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
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OwnerLocation {
    Local(LocalId),
    Temporary(ValueId),
    Field { base: Box<OwnerLocation>, name: String },
    VariantField { base: Box<OwnerLocation>, variant: String, index: u32 },
    GenericPayload { base: Box<OwnerLocation>, index: u32 },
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
pub enum OwnerOrigin {
    OwnParameter { local: LocalId },
    SsaValue { value: ValueId },
    Field { parent: ValueId, name: String },
    VariantPayload { parent: ValueId, variant: String, index: u32 },
    GenericPayload { parent: ValueId, index: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnerAction {
    AcquireParameter { owner: OwnerId, local: LocalId },
    Materialize { owner: OwnerId, value: ValueId, location: OwnerLocation },
    Move { place: PlacePath },
    Borrow { place: PlacePath, loan: LoanId, mutable: bool },
    EndBorrow { loan: LoanId, conditional: bool },
    Drop { place: PlacePath, conditional: bool },
    Bind { source: OwnerLocation, destination: OwnerLocation },
    Replace { source: OwnerLocation, destination: OwnerLocation },
    TransferCall {
        source: OwnerLocation,
        call: ValueId,
        callee: String,
        parameter_index: Option<u32>,
    },
    Return { source: OwnerLocation, value: ValueId },
    StoreField { source: OwnerLocation, destination: OwnerLocation },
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
    pub definitions: Vec<OwnerDefinition>,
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

fn expr<'a>(function: &'a FrontendFunction, id: ValueId) -> Result<&'a crate::verified_ir::FrontendExpression, String> {
    function.expressions.get(id.0 as usize)
        .filter(|item| item.id == id)
        .ok_or_else(|| format!("ValueId {} inexistente en modelo de propietarios", id.0))
}

fn location_for_value(function: &FrontendFunction, id: ValueId) -> Result<OwnerLocation, String> {
    if let Some((_, local)) = function.temporary_values.iter().find(|(value, _)| *value == id) {
        return Ok(OwnerLocation::Local(*local));
    }
    let item = expr(function, id)?;
    match &item.kind {
        FrontendExpressionKind::Local(local) => Ok(OwnerLocation::Local(*local)),
        FrontendExpressionKind::Field { base, name } =>
            Ok(OwnerLocation::Field { base: Box::new(location_for_value(function, *base)?), name: name.clone() }),
        _ => Ok(OwnerLocation::Temporary(id)),
    }
}

fn location_for_place(place: &PlacePath) -> OwnerLocation {
    let mut location = OwnerLocation::Local(place.local);
    for projection in &place.projections {
        location = match projection {
            Projection::Field(name) => OwnerLocation::Field { base: Box::new(location), name: name.clone() },
            Projection::VariantField { variant, index } =>
                OwnerLocation::VariantField { base: Box::new(location), variant: variant.clone(), index: *index },
            Projection::DynamicIndex => OwnerLocation::GenericPayload { base: Box::new(location), index: u32::MAX },
        };
    }
    location
}

fn is_owned_value(function: &FrontendFunction, id: ValueId) -> bool {
    expr(function, id).is_ok_and(|item| item.ty.is_resource())
}

fn owner_id(function_index: u32, index: u32, kind: OwnerIdentityKind) -> OwnerId {
    OwnerId { function: function_index, index, kind }
}

fn value_definition(function: &FrontendFunction, function_index: u32, id: ValueId) -> Result<OwnerDefinition, String> {
    let item = expr(function, id)?;
    Ok(OwnerDefinition {
        id: owner_id(function_index, id.0, OwnerIdentityKind::SsaValue),
        ty: item.ty.clone(),
        origin: OwnerOrigin::SsaValue { value: id },
        location: location_for_value(function, id)?,
    })
}

fn callee_name(callable: &FrontendCallable) -> String {
    match callable {
        FrontendCallable::Named(name) => name.clone(),
        FrontendCallable::Value(value) => format!("indirect#{}", value.0),
        FrontendCallable::Method { name, .. } => format!("method::{name}"),
    }
}

fn lower_function(function: &FrontendFunction, function_index: u32) -> Result<OwnerFunction, String> {
    let mut definitions = Vec::new();
    let mut definition_ids = BTreeSet::new();

    for parameter in &function.params {
        let local = function.locals.get(parameter.local.0 as usize)
            .ok_or_else(|| format!("parámetro con LocalId {} inexistente", parameter.local.0))?;
        if parameter.mode == ParamMode::Own && local.ty.is_resource() {
            let id = owner_id(function_index, parameter.local.0, OwnerIdentityKind::Parameter);
            if !definition_ids.insert(id) { return Err("identidad de parámetro duplicada".into()); }
            definitions.push(OwnerDefinition {
                id, ty: local.ty.clone(), origin: OwnerOrigin::OwnParameter { local: parameter.local },
                location: OwnerLocation::Local(parameter.local),
            });
        }
    }

    for item in &function.expressions {
        if item.ty.is_resource() && !matches!(item.kind, FrontendExpressionKind::Local(_) | FrontendExpressionKind::Field { .. }) {
            let definition = value_definition(function, function_index, item.id)?;
            if !definition_ids.insert(definition.id) {
                return Err(format!("identidad duplicada para ValueId {}", item.id.0));
            }
            definitions.push(definition);
        }
    }

    let definition_by_location: BTreeMap<_, _> = definitions.iter()
        .map(|definition| (definition.location.clone(), definition.clone())).collect();
    let temporary_by_local: BTreeMap<_, _> = function.temporary_values.iter()
        .map(|(value, local)| (*local, *value)).collect();

    let mut blocks = Vec::with_capacity(function.ownership_cfg.blocks.len());
    for block in &function.ownership_cfg.blocks {
        let mut actions = Vec::new();
        if block.id == function.ownership_cfg.entry {
            for parameter in &function.params {
                if parameter.mode == ParamMode::Own {
                    if let Some(definition) = definitions.iter().find(|definition|
                        definition.origin == OwnerOrigin::OwnParameter { local: parameter.local }) {
                        actions.push(OwnerAction::AcquireParameter { owner: definition.id, local: parameter.local });
                    }
                }
            }
        }

        for instruction in &block.instructions {
            match instruction {
                OwnershipInstruction::Event(event) => match event {
                    OwnershipEvent::Move { place } => {
                        let location = location_for_place(place);
                        if let OwnerLocation::Local(local) = location {
                            if let Some(value) = temporary_by_local.get(&local) {
                                if let Some(definition) = definitions.iter().find(|definition|
                                    definition.origin == OwnerOrigin::SsaValue { value: *value }) {
                                    actions.push(OwnerAction::Materialize {
                                        owner: definition.id, value: *value, location: definition.location.clone(),
                                    });
                                }
                            }
                        }
                        actions.push(OwnerAction::Move { place: place.clone() });
                    }
                    OwnershipEvent::BorrowShared { loan, origin, .. } =>
                        actions.push(OwnerAction::Borrow { place: origin.clone(), loan: *loan, mutable: false }),
                    OwnershipEvent::BorrowMut { loan, origin, .. } =>
                        actions.push(OwnerAction::Borrow { place: origin.clone(), loan: *loan, mutable: true }),
                    OwnershipEvent::EndBorrow { loan } =>
                        actions.push(OwnerAction::EndBorrow { loan: *loan, conditional: false }),
                    OwnershipEvent::EndBorrowIfActive { loan } =>
                        actions.push(OwnerAction::EndBorrow { loan: *loan, conditional: true }),
                    OwnershipEvent::Drop { place, .. } =>
                        actions.push(OwnerAction::Drop { place: place.clone(), conditional: true }),
                    OwnershipEvent::Init { .. } | OwnershipEvent::Read { .. } | OwnershipEvent::AssumeVariant { .. } => {}
                },
                OwnershipInstruction::Operation(operation) => match operation {
                    OwnershipOperation::Declare { local, value } => {
                        if is_owned_value(function, *value) {
                            let definition = value_definition(function, function_index, *value)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id, value: *value, location: definition.location.clone(),
                            });
                            actions.push(OwnerAction::Bind {
                                source: location_for_value(function, *value)?,
                                destination: OwnerLocation::Local(*local),
                            });
                        }
                    }
                    OwnershipOperation::AssignLocal { local, value } => {
                        if is_owned_value(function, *value) {
                            let definition = value_definition(function, function_index, *value)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id, value: *value, location: definition.location.clone(),
                            });
                            actions.push(OwnerAction::Replace {
                                source: location_for_value(function, *value)?,
                                destination: OwnerLocation::Local(*local),
                            });
                        }
                    }
                    OwnershipOperation::AssignPlace { target, value } => {
                        if is_owned_value(function, *value) {
                            let source = location_for_value(function, *value)?;
                            let destination = location_for_value(function, *target)?;
                            let definition = value_definition(function, function_index, *value)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id, value: *value, location: definition.location.clone(),
                            });
                            if matches!(destination, OwnerLocation::Field { .. } | OwnerLocation::VariantField { .. } | OwnerLocation::GenericPayload { .. }) {
                                actions.push(OwnerAction::StoreField { source, destination });
                            } else {
                                actions.push(OwnerAction::Bind { source, destination });
                            }
                        }
                    }
                    OwnershipOperation::Invoke { call } => {
                        let call_expr = expr(function, *call)?;
                        if let FrontendExpressionKind::Call { callee, arguments, argument_modes, receiver_mode, .. } = &call_expr.kind {
                            let name = callee_name(callee);
                            let wrapper_variant = match callee {
                                FrontendCallable::Named(name) if matches!(name.as_str(), "Some" | "Ok" | "Err") => Some(name.clone()),
                                _ => None,
                            };
                            for (index, argument) in arguments.iter().enumerate() {
                                if argument_modes.get(index) == Some(&ParamMode::Own) && is_owned_value(function, *argument) {
                                    let source = location_for_value(function, *argument)?;
                                    if let Some(variant) = &wrapper_variant {
                                        let definition = value_definition(function, function_index, *call)?;
                                        actions.push(OwnerAction::Materialize {
                                            owner: definition.id, value: *call, location: definition.location.clone(),
                                        });
                                        actions.push(OwnerAction::Wrap {
                                            source, wrapper: *call, variant: variant.clone(), field_index: 0,
                                        });
                                    } else {
                                        actions.push(OwnerAction::TransferCall {
                                            source, call: *call, callee: name.clone(), parameter_index: Some(index as u32),
                                        });
                                    }
                                }
                            }
                            if let (FrontendCallable::Method { receiver, .. }, Some(ParamMode::Own)) = (callee, receiver_mode) {
                                if is_owned_value(function, *receiver) {
                                    actions.push(OwnerAction::TransferCall {
                                        source: location_for_value(function, *receiver)?, call: *call,
                                        callee: name.clone(), parameter_index: None,
                                    });
                                }
                            }
                        }
                        if call_expr.ty.is_resource() {
                            let definition = value_definition(function, function_index, *call)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id, value: *call, location: definition.location.clone(),
                            });
                        }
                    }
                    OwnershipOperation::Evaluate(value) => {
                        if is_owned_value(function, *value) {
                            let definition = value_definition(function, function_index, *value)?;
                            actions.push(OwnerAction::Materialize {
                                owner: definition.id, value: *value, location: definition.location.clone(),
                            });
                        }
                    }
                },
            }
        }

        if let OwnershipTerminator::Return(Some(value)) = &block.terminator {
            if is_owned_value(function, *value) {
                actions.push(OwnerAction::Return { source: location_for_value(function, *value)?, value: *value });
            }
        }
        blocks.push(OwnerBlock { id: block.id, actions, terminator: block.terminator.clone() });
    }

    let _ = definition_by_location;
    Ok(OwnerFunction {
        name: function.name.clone(), function_index, return_type: function.return_type.clone(),
        definitions, blocks, entry: function.ownership_cfg.entry,
    })
}

pub fn lower(module: &FrontendModule) -> Result<OwnerModule, Vec<OwnerModelError>> {
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    for (index, function) in module.functions.iter().enumerate() {
        match u32::try_from(index).map_err(|_| "demasiadas funciones".to_string())
            .and_then(|index| lower_function(function, index)) {
            Ok(function) => functions.push(function),
            Err(message) => errors.push(OwnerModelError { function: function.name.clone(), block: None, message }),
        }
    }
    if errors.is_empty() { Ok(OwnerModule { functions }) } else { Err(errors) }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FlowState {
    locations: BTreeMap<OwnerLocation, OwnerId>,
    transit: BTreeMap<OwnerLocation, OwnerId>,
    states: BTreeMap<OwnerId, OwnerState>,
    loans: BTreeMap<LoanId, (OwnerId, bool)>,
}

fn take_owner(state: &mut FlowState, location: &OwnerLocation) -> Result<OwnerId, String> {
    if let Some(owner) = state.transit.remove(location) {
        return Ok(owner);
    }
    let owner = state.locations.remove(location)
        .ok_or_else(|| format!("no existe propietario válido en {location:?}"))?;
    if !matches!(state.states.get(&owner), Some(OwnerState::Valid | OwnerState::BorrowedShared)) {
        return Err(format!("el propietario {owner:?} no está disponible para transferencia"));
    }
    if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
        return Err(format!("no se puede transferir {owner:?} mientras tiene préstamos activos"));
    }
    state.states.insert(owner, OwnerState::InTransit);
    Ok(owner)
}

fn successors(terminator: &OwnershipTerminator) -> Vec<u32> {
    match terminator {
        OwnershipTerminator::Jump(target) => vec![*target],
        OwnershipTerminator::Branch { then_block, else_block, .. } => vec![*then_block, *else_block],
        OwnershipTerminator::Match { arms, otherwise, .. } =>
            arms.iter().map(|(_, target)| *target).chain(std::iter::once(*otherwise)).collect(),
        OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
        OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
        OwnershipTerminator::Return(_) | OwnershipTerminator::Propagate { .. } | OwnershipTerminator::Unreachable => Vec::new(),
    }
}

fn join_states(left: &FlowState, right: &FlowState) -> Result<FlowState, String> {
    if left == right { return Ok(left.clone()); }
    let mut joined = FlowState::default();
    let mut locations = BTreeSet::new();
    locations.extend(left.locations.keys().cloned());
    locations.extend(right.locations.keys().cloned());
    for location in locations {
        match (left.locations.get(&location), right.locations.get(&location)) {
            (Some(a), Some(b)) if a == b => { joined.locations.insert(location, *a); }
            (None, None) => {}
            _ => return Err(format!("unión ambigua de propietarios en {location:?}; falta una identidad phi demostrable")),
        }
    }
    if left.transit != right.transit || left.loans != right.loans {
        return Err("la unión de ramas contiene transferencias o préstamos incompatibles".into());
    }
    joined.transit = left.transit.clone();
    joined.loans = left.loans.clone();
    let mut owners = BTreeSet::new();
    owners.extend(left.states.keys().copied());
    owners.extend(right.states.keys().copied());
    for owner in owners {
        let a = left.states.get(&owner).copied().unwrap_or(OwnerState::Uninitialized);
        let b = right.states.get(&owner).copied().unwrap_or(OwnerState::Uninitialized);
        joined.states.insert(owner, if a == b { a } else { OwnerState::MaybeValid });
    }
    Ok(joined)
}

fn apply_action(
    function: &OwnerFunction,
    block: u32,
    action: &OwnerAction,
    state: &mut FlowState,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    temp_values: &BTreeMap<LocalId, ValueId>,
) -> Result<(), String> {
    match action {
        OwnerAction::AcquireParameter { owner, local } => {
            if state.locations.insert(OwnerLocation::Local(*local), *owner).is_some() {
                return Err(format!("el parámetro own {local:?} ya tiene propietario"));
            }
            state.states.insert(*owner, OwnerState::Valid);
        }
        OwnerAction::Materialize { owner, location, .. } => {
            match state.states.get(owner) {
                Some(OwnerState::Valid | OwnerState::InTransit) => {}
                Some(other) => return Err(format!("identidad {owner:?} materializada en estado {other:?}")),
                None => {
                    if state.locations.contains_key(location) {
                        return Err(format!("materialización sobrescribe propietario vivo en {location:?}"));
                    }
                    state.locations.insert(location.clone(), *owner);
                    state.states.insert(*owner, OwnerState::Valid);
                }
            }
        }
        OwnerAction::Move { place } => {
            let location = location_for_place(place);
            if !state.locations.contains_key(&location) {
                if let OwnerLocation::Local(local) = location {
                    if let Some(value) = temp_values.get(&local) {
                        if let Some(definition) = definitions.values().find(|definition|
                            definition.origin == OwnerOrigin::SsaValue { value: *value }) {
                            if !state.locations.contains_key(&definition.location) {
                                state.locations.insert(definition.location.clone(), definition.id);
                                state.states.insert(definition.id, OwnerState::Valid);
                            }
                        }
                    }
                }
            }
            let owner = state.locations.remove(&location)
                .ok_or_else(|| format!("movimiento sin propietario en {location:?}"))?;
            if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
                return Err(format!("movimiento de {owner:?} con préstamos activos"));
            }
            state.states.insert(owner, OwnerState::InTransit);
            state.transit.insert(location, owner);
        }
        OwnerAction::Borrow { place, loan, mutable } => {
            let location = location_for_place(place);
            let owner = *state.locations.get(&location)
                .ok_or_else(|| format!("préstamo de un lugar sin propietario: {location:?}"))?;
            if state.loans.values().any(|(other, other_mut)| *other == owner && (*mutable || *other_mut)) {
                return Err(format!("préstamo incompatible del propietario {owner:?}"));
            }
            state.loans.insert(*loan, (owner, *mutable));
            state.states.insert(owner, if *mutable { OwnerState::BorrowedMutable } else { OwnerState::BorrowedShared });
        }
        OwnerAction::EndBorrow { loan, conditional } => {
            if let Some((owner, _)) = state.loans.remove(loan) {
                let still_borrowed = state.loans.values().any(|(other, _)| *other == owner);
                if !still_borrowed { state.states.insert(owner, OwnerState::Valid); }
            } else if !conditional {
                return Err(format!("fin de préstamo inexistente {loan:?}"));
            }
        }
        OwnerAction::Drop { place, conditional } => {
            let location = location_for_place(place);
            if let Some(owner) = state.locations.remove(&location) {
                if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
                    return Err(format!("destrucción de {owner:?} con préstamos activos"));
                }
                state.states.insert(owner, OwnerState::Destroyed);
            } else if !conditional {
                return Err(format!("Drop de propietario inexistente en {location:?}"));
            }
        }
        OwnerAction::Bind { source, destination } => {
            let owner = take_owner(state, source)?;
            if state.locations.contains_key(destination) {
                return Err(format!("asignación sin retirar propietario anterior de {destination:?}"));
            }
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
        }
        OwnerAction::Replace { source, destination } => {
            let owner = take_owner(state, source)?;
            if state.locations.contains_key(destination) {
                return Err(format!("reemplazo sin destruir explícitamente el propietario anterior de {destination:?}"));
            }
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
        }
        OwnerAction::TransferCall { source, .. } => {
            let owner = take_owner(state, source)?;
            state.states.insert(owner, OwnerState::Transferred);
        }
        OwnerAction::Return { source, .. } => {
            let owner = take_owner(state, source)?;
            state.states.insert(owner, OwnerState::Returned);
        }
        OwnerAction::StoreField { source, destination } => {
            let owner = take_owner(state, source)?;
            if state.locations.contains_key(destination) {
                return Err(format!("almacenamiento en campo sobrescribe propietario vivo {destination:?}"));
            }
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
        }
        OwnerAction::Wrap { source, wrapper, variant, field_index } => {
            let owner = take_owner(state, source)?;
            let base = definitions.values().find(|definition|
                definition.origin == OwnerOrigin::SsaValue { value: *wrapper })
                .map(|definition| definition.location.clone())
                .ok_or_else(|| format!("wrapper ValueId {} no tiene identidad propietaria", wrapper.0))?;
            let destination = OwnerLocation::VariantField {
                base: Box::new(base), variant: variant.clone(), index: *field_index,
            };
            if state.locations.contains_key(&destination) {
                return Err(format!("payload de variante ya contiene propietario en {destination:?}"));
            }
            state.locations.insert(destination, owner);
            state.states.insert(owner, OwnerState::Valid);
        }
    }
    let _ = (function, block);
    Ok(())
}

pub fn verify(module: &OwnerModule, frontend: &FrontendModule) -> Result<(), Vec<OwnerModelError>> {
    let mut errors = Vec::new();
    if module.functions.len() != frontend.functions.len() {
        return Err(vec![OwnerModelError { function: "<module>".into(), block: None, message: "cantidad de funciones distinta entre frontend y modelo de propietarios".into() }]);
    }
    for (owner_function, source_function) in module.functions.iter().zip(&frontend.functions) {
        let mut ids = BTreeSet::new();
        let mut definitions = BTreeMap::new();
        for definition in &owner_function.definitions {
            if definition.id.function != owner_function.function_index || !ids.insert(definition.id) {
                errors.push(OwnerModelError { function: owner_function.name.clone(), block: None, message: "identidad de propietario duplicada o perteneciente a otra función".into() });
            }
            if !definition.ty.is_resource() {
                errors.push(OwnerModelError { function: owner_function.name.clone(), block: None, message: format!("propietario {} asociado a tipo no propietario {:?}", definition.id.index, definition.ty) });
            }
            definitions.insert(definition.id, definition.clone());
        }
        if owner_function.blocks.len() != source_function.ownership_cfg.blocks.len()
            || owner_function.entry != source_function.ownership_cfg.entry {
            errors.push(OwnerModelError { function: owner_function.name.clone(), block: None, message: "CFG del modelo de propietarios no coincide con Ownership CFG".into() });
            continue;
        }
        let temp_values: BTreeMap<_, _> = source_function.temporary_values.iter().map(|(value, local)| (*local, *value)).collect();
        let by_location: BTreeMap<_, _> = definitions.values().map(|definition| (definition.location.clone(), definition.id)).collect();
        let mut incoming: BTreeMap<u32, FlowState> = BTreeMap::new();
        incoming.insert(owner_function.entry, FlowState::default());
        let mut queue = VecDeque::from([owner_function.entry]);
        let mut reported_joins = BTreeSet::new();
        let mut iterations = 0usize;
        while let Some(block_id) = queue.pop_front() {
            iterations += 1;
            if iterations > owner_function.blocks.len().saturating_mul(64).max(64) {
                errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block_id), message: "el análisis de propietarios no converge; se rechaza el CFG".into() });
                break;
            }
            let Some(block) = owner_function.blocks.get(block_id as usize) else {
                errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block_id), message: "bloque de propietarios inexistente".into() });
                continue;
            };
            let mut state = incoming.get(&block_id).cloned().unwrap_or_default();
            for action in &block.actions {
                if let Err(message) = apply_action(owner_function, block_id, action, &mut state, &definitions, &temp_values) {
                    errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block_id), message });
                }
            }
            if matches!(block.terminator, OwnershipTerminator::Return(_) | OwnershipTerminator::Propagate { .. } | OwnershipTerminator::Unreachable) {
                if !state.transit.is_empty() {
                    errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block_id), message: "la función termina con propietarios en tránsito sin transferir ni retornar".into() });
                }
                if !state.loans.is_empty() {
                    errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block_id), message: "la función termina con préstamos activos".into() });
                }
                if state.locations.values().any(|owner| matches!(state.states.get(owner), Some(OwnerState::Valid | OwnerState::BorrowedShared | OwnerState::BorrowedMutable | OwnerState::MaybeValid))) {
                    errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block_id), message: "la función termina con propietarios vivos sin Drop, transferencia o retorno".into() });
                }
            }
            for successor in successors(&block.terminator) {
                if successor as usize >= owner_function.blocks.len() {
                    errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block_id), message: format!("arista hacia bloque inexistente {successor}") });
                    continue;
                }
                match incoming.get(&successor) {
                    None => { incoming.insert(successor, state.clone()); queue.push_back(successor); }
                    Some(previous) => match join_states(previous, &state) {
                        Ok(joined) if &joined != previous => { incoming.insert(successor, joined); queue.push_back(successor); }
                        Ok(_) => {}
                        Err(message) => {
                            if reported_joins.insert(successor) {
                                errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(successor), message });
                            }
                        }
                    }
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
                    errors.push(OwnerModelError { function: owner_function.name.clone(), block: Some(block.id), message: "acción refiere identidad de propietario no declarada".into() });
                }
            }
        }
        let _ = by_location;
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
