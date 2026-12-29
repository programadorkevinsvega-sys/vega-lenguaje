//! Multi-function ownership/Drop conformance executor.
//!
//! This deterministic harness runs selected paths through verified frontend
//! CFGs. It executes ordered calls, transfers owned values between isolated
//! frames, and preserves owner identity across parameters and return slots.
//! Branch decisions are supplied by tests; this is not a source interpreter,
//! a production runtime, an FFI executor, or a backend.

use std::collections::{BTreeMap, BTreeSet};

use crate::drop_glue::{
    execute_drop_glue, infer_drop_path_move_destination, layout_type_from_ir_type,
    put_drop_value_at_path, take_drop_value_at_path, DropGluePlan, DropPathDestination,
    DropPathExit, DropPathSlots, DropRuntime, DropValue,
};
use crate::ownership_cfg::{
    self, OwnershipEvent, OwnershipInstruction, OwnershipOperation, OwnershipTerminator, PlacePath,
    Projection,
};
use crate::verified_ir::{
    FrontendCallable, FrontendExpression, FrontendExpressionKind, FrontendFunction, FrontendModule,
    LayoutType, LocalId, ParamMode, Type, ValueId,
};

const MAX_CALL_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DropOwnerId(pub u64);

/// Owner identities for projections relative to a transferred aggregate.
pub type DropOwnerPathIds = Vec<(Vec<Projection>, DropOwnerId)>;

/// Nested owner identities grouped by positional call argument.
pub type DropArgumentOwnerPathIds = Vec<(usize, DropOwnerPathIds)>;

#[derive(Debug)]
pub struct DropProgramOwnedValue {
    pub identity: DropOwnerId,
    pub value: DropValue,
    pub child_identities: Vec<(Vec<Projection>, DropOwnerId)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropCallTrace {
    pub caller: String,
    pub call: ValueId,
    pub callee: String,
    pub receiver_owner: Option<DropOwnerId>,
    pub receiver_child_owners: DropOwnerPathIds,
    pub argument_owners: Vec<(usize, DropOwnerId)>,
    pub argument_child_owners: DropArgumentOwnerPathIds,
    pub returned_owner: Option<DropOwnerId>,
    pub returned_child_owners: DropOwnerPathIds,
}

#[derive(Debug)]
pub struct DropProgramResult {
    pub exit: DropPathExit,
    pub returned: Option<DropProgramOwnedValue>,
    pub calls: Vec<DropCallTrace>,
    pub destroyed_owners: Vec<DropOwnerId>,
    /// Frames cleaned after a panic/Unreachable, ordered inner-most first.
    pub unwound_frames: Vec<String>,
    pub max_call_depth: usize,
}

pub type DropProgramPaths = BTreeMap<String, Vec<u32>>;

#[derive(Debug)]
struct PendingValue {
    source: PlacePath,
    ty: Type,
    value: DropValue,
    owners: BTreeMap<Vec<Projection>, DropOwnerId>,
}

#[derive(Default)]
struct PendingCallTransfers {
    receiver: Option<PendingValue>,
    arguments: BTreeMap<usize, PendingValue>,
}

struct FrameOutcome {
    exit: DropPathExit,
    returned: Option<PendingValue>,
}

struct ExecutionContext<'a, R: DropRuntime> {
    module: &'a FrontendModule,
    paths: &'a DropProgramPaths,
    plans: &'a BTreeMap<LayoutType, DropGluePlan>,
    runtime: &'a mut R,
    state: &'a mut ExecutionState,
}

#[derive(Default)]
struct ExecutionState {
    next_owner_id: u64,
    active: BTreeSet<DropOwnerId>,
    in_transit: BTreeSet<DropOwnerId>,
    destroyed: BTreeSet<DropOwnerId>,
    escaped: BTreeSet<DropOwnerId>,
    calls: Vec<DropCallTrace>,
    unwound_frames: Vec<String>,
    max_call_depth: usize,
}

impl ExecutionState {
    fn new_id(&mut self) -> DropOwnerId {
        let id = DropOwnerId(self.next_owner_id);
        self.next_owner_id = self
            .next_owner_id
            .checked_add(1)
            .expect("DropOwnerId exhausted");
        id
    }

    fn register_owner_tree(
        &mut self,
        place: &PlacePath,
        value: &DropValue,
        owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    ) {
        let id = self.new_id();
        self.active.insert(id);
        owners.insert(place.clone(), id);
        self.register_nested_owners(place, value, owners);
    }

    fn register_nested_owners(
        &mut self,
        place: &PlacePath,
        value: &DropValue,
        owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    ) {
        match value {
            DropValue::Struct(fields) => {
                for (name, child) in fields {
                    let Some(child) = child.as_deref() else {
                        continue;
                    };
                    if !drop_value_contains_owner(child) {
                        continue;
                    }
                    let mut child_place = place.clone();
                    child_place
                        .projections
                        .push(Projection::Field(name.clone()));
                    let id = self.new_id();
                    self.active.insert(id);
                    owners.insert(child_place.clone(), id);
                    self.register_nested_owners(&child_place, child, owners);
                }
            }
            DropValue::Enum { variant, fields } => {
                for (index, child) in fields.iter().enumerate() {
                    let Some(child) = child.as_deref() else {
                        continue;
                    };
                    if !drop_value_contains_owner(child) {
                        continue;
                    }
                    let mut child_place = place.clone();
                    child_place.projections.push(Projection::VariantField {
                        variant: variant.clone(),
                        index: index as u32,
                    });
                    let id = self.new_id();
                    self.active.insert(id);
                    owners.insert(child_place.clone(), id);
                    self.register_nested_owners(&child_place, child, owners);
                }
            }
            // Option/Result/List/Map have no statically addressable child
            // projection in PlacePath v0; retain their aggregate identity.
            DropValue::Unit
            | DropValue::Bool(_)
            | DropValue::I64(_)
            | DropValue::F64(_)
            | DropValue::String(_)
            | DropValue::StringBuffer { .. }
            | DropValue::Error(_)
            | DropValue::External(_)
            | DropValue::Future { .. }
            | DropValue::Option(_)
            | DropValue::Result(_)
            | DropValue::List(_)
            | DropValue::Map(_)
            | DropValue::ListBuffer { .. }
            | DropValue::MapBuffer { .. } => {}
        }
    }

    fn take_owner_subtree(
        &mut self,
        source: &PlacePath,
        owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    ) -> Result<BTreeMap<Vec<Projection>, DropOwnerId>, String> {
        let matching: Vec<(PlacePath, DropOwnerId)> = owners
            .iter()
            .filter(|(place, _)| place_is_within(place, source))
            .map(|(place, id)| (place.clone(), *id))
            .collect();
        let mut relative = BTreeMap::new();
        for (place, id) in &matching {
            owners.remove(place);
            relative.insert(place.projections[source.projections.len()..].to_vec(), *id);
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = relative.entry(Vec::new()) {
            let id = self.new_id();
            self.active.insert(id);
            entry.insert(id);
        }
        for id in relative.values() {
            if !self.active.remove(id) {
                return Err(format!(
                    "identidad de propietario {:?} no estaba activa al mover {:?}",
                    id, source
                ));
            }
            if !self.in_transit.insert(*id) {
                return Err(format!(
                    "identidad de propietario {:?} ya estaba en tránsito",
                    id
                ));
            }
        }
        Ok(relative)
    }

    fn install_owner_subtree(
        &mut self,
        destination: &PlacePath,
        relative: BTreeMap<Vec<Projection>, DropOwnerId>,
        owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    ) -> Result<(), String> {
        for (suffix, id) in relative {
            if !self.in_transit.remove(&id) {
                return Err(format!(
                    "identidad de propietario {:?} no estaba pendiente de transferencia",
                    id
                ));
            }
            if self.destroyed.contains(&id) || !self.active.insert(id) {
                return Err(format!(
                    "la identidad de propietario {:?} ya está destruida o instalada",
                    id
                ));
            }
            let mut place = destination.clone();
            place.projections.extend(suffix);
            if owners.insert(place.clone(), id).is_some() {
                return Err(format!(
                    "el destino {:?} ya contiene una identidad de propietario",
                    place
                ));
            }
        }
        Ok(())
    }

    fn mark_destroyed(
        &mut self,
        place: &PlacePath,
        owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    ) -> Result<(), String> {
        // A Drop must consume an existing owner identity. Unlike a move into
        // a fresh destination, destruction must never synthesize a new owner
        // for an already-moved or already-destroyed place.
        if !owners.contains_key(place) {
            return Err(format!("Drop sin propietario activo para {:?}", place));
        }
        let relative = self.take_owner_subtree(place, owners)?;
        for id in relative.values() {
            if !self.in_transit.remove(id) {
                return Err(format!(
                    "el propietario {:?} no estaba en tránsito para Drop",
                    id
                ));
            }
            if !self.destroyed.insert(*id) {
                return Err(format!("doble destrucción detectada para {:?}", id));
            }
        }
        Ok(())
    }

    fn escape_returned(&mut self, value: &PendingValue) -> Result<(), String> {
        for id in value.owners.values() {
            if !self.in_transit.remove(id) {
                return Err(format!(
                    "el propietario retornado {:?} no estaba en tránsito",
                    id
                ));
            }
            self.escaped.insert(*id);
        }
        Ok(())
    }
}

fn drop_value_contains_owner(value: &DropValue) -> bool {
    match value {
        DropValue::String(_)
        | DropValue::StringBuffer { .. }
        | DropValue::Error(_)
        | DropValue::External(_)
        | DropValue::Future { .. }
        | DropValue::List(_)
        | DropValue::Map(_)
        | DropValue::ListBuffer { .. }
        | DropValue::MapBuffer { .. } => true,
        DropValue::Struct(fields) => fields
            .values()
            .any(|value| value.as_deref().is_some_and(drop_value_contains_owner)),
        DropValue::Enum { fields, .. } => fields
            .iter()
            .any(|value| value.as_deref().is_some_and(drop_value_contains_owner)),
        DropValue::Option(value) => value.as_deref().is_some_and(drop_value_contains_owner),
        DropValue::Result(value) => match value {
            Ok(value) | Err(value) => drop_value_contains_owner(value),
        },
        DropValue::Unit | DropValue::Bool(_) | DropValue::I64(_) | DropValue::F64(_) => false,
    }
}

fn place_is_within(place: &PlacePath, prefix: &PlacePath) -> bool {
    place.local == prefix.local
        && place.projections.len() >= prefix.projections.len()
        && place.projections[..prefix.projections.len()] == prefix.projections
}

fn local_declaration(
    function: &FrontendFunction,
    local: LocalId,
) -> Result<&crate::verified_ir::FrontendLocal, String> {
    function
        .locals
        .get(local.0 as usize)
        .filter(|declaration| declaration.id == local)
        .ok_or_else(|| {
            format!(
                "la función '{}' no declara LocalId {}",
                function.name, local.0
            )
        })
}

fn empty_frame_slots(function: &FrontendFunction) -> DropPathSlots {
    function
        .locals
        .iter()
        .map(|local| (local.id, None))
        .collect()
}

fn pending_root_identity(value: &PendingValue) -> Result<DropOwnerId, String> {
    value.owners.get(&Vec::new()).copied().ok_or_else(|| {
        format!(
            "la transferencia desde {:?} no conserva una identidad raíz",
            value.source
        )
    })
}

fn pending_child_identities(value: &PendingValue) -> DropOwnerPathIds {
    value
        .owners
        .iter()
        .filter(|(path, _)| !path.is_empty())
        .map(|(path, id)| (path.clone(), *id))
        .collect()
}

fn type_of_place(function: &FrontendFunction, place: &PlacePath) -> Result<Type, String> {
    if place.projections.is_empty() {
        return Ok(local_declaration(function, place.local)?.ty.clone());
    }
    function
        .expressions
        .iter()
        .find_map(|expression| {
            (crate::drop_glue::drop_path_place_of(function, expression.id).as_ref() == Some(place))
                .then(|| expression.ty.clone())
        })
        .ok_or_else(|| {
            format!(
                "no se pudo resolver el tipo de la proyección propietaria {:?} en '{}'",
                place, function.name
            )
        })
}

fn take_pending(
    function: &FrontendFunction,
    source: &PlacePath,
    slots: &mut DropPathSlots,
    owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    state: &mut ExecutionState,
) -> Result<PendingValue, String> {
    let ty = type_of_place(function, source)?;
    let slot = slots
        .get_mut(&source.local)
        .ok_or_else(|| format!("falta el slot origen LocalId {}", source.local.0))?;
    let value = take_drop_value_at_path(slot, &source.projections)?
        .ok_or_else(|| format!("Move sin valor vivo en {:?}", source))?;
    let owners = state.take_owner_subtree(source, owners)?;
    Ok(PendingValue {
        source: source.clone(),
        ty,
        value,
        owners,
    })
}

fn install_pending(
    pending: PendingValue,
    destination: &PlacePath,
    slots: &mut DropPathSlots,
    owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    state: &mut ExecutionState,
) -> Result<(), String> {
    let slot = slots
        .get_mut(&destination.local)
        .ok_or_else(|| format!("falta el slot de destino LocalId {}", destination.local.0))?;
    if destination.projections.is_empty() {
        if slot.is_some() {
            return Err(format!(
                "se intentó sobrescribir un propietario vivo en {:?}",
                destination
            ));
        }
        *slot = Some(pending.value);
    } else {
        put_drop_value_at_path(slot, &destination.projections, pending.value)?;
    }
    state.install_owner_subtree(destination, pending.owners, owners)
}

fn resolve_function<'a>(
    module: &'a FrontendModule,
    caller: &FrontendFunction,
    call: &FrontendExpression,
) -> Result<(&'a FrontendFunction, Option<ValueId>), String> {
    let FrontendExpressionKind::Call { callee, .. } = &call.kind else {
        return Err(format!("ValueId {} no contiene Call", call.id.0));
    };
    match callee {
        FrontendCallable::Named(name) => {
            let mut matches = module
                .functions
                .iter()
                .filter(|function| function.name == *name);
            let function = matches.next().ok_or_else(|| {
                format!("la llamada '{}' no tiene un cuerpo Vega verificable", name)
            })?;
            if matches.next().is_some() {
                return Err(format!("la llamada '{}' es ambigua", name));
            }
            Ok((function, None))
        }
        FrontendCallable::Method { receiver, name } => {
            let receiver_type = caller
                .expressions
                .get(receiver.0 as usize)
                .filter(|expression| expression.id == *receiver)
                .map(|expression| &expression.ty)
                .ok_or_else(|| format!("receptor ValueId {} inexistente", receiver.0))?;
            let mut candidates = module.functions.iter().filter(|function| {
                function.name.rsplit("::").next() == Some(name.as_str())
                    && function.params.first().is_some_and(|parameter| {
                        local_declaration(function, parameter.local)
                            .is_ok_and(|local| local.name == "self" && &local.ty == receiver_type)
                    })
            });
            let function = candidates.next().ok_or_else(|| {
                format!(
                    "el método '{}::{}' no tiene cuerpo Vega compatible",
                    receiver_type_name(receiver_type),
                    name
                )
            })?;
            if candidates.next().is_some() {
                return Err(format!("el método '{}' es ambiguo", name));
            }
            Ok((function, Some(*receiver)))
        }
        FrontendCallable::Value(value) => Err(format!(
            "la llamada indirecta ValueId {} no tiene identidad ejecutable en el harness",
            value.0
        )),
    }
}

fn receiver_type_name(ty: &Type) -> String {
    match ty {
        Type::Vega { head, .. } => head.clone(),
        Type::Resource(name) => name.clone(),
        Type::String => "String".into(),
        _ => format!("{ty:?}"),
    }
}

fn validate_call_shape(
    caller: &FrontendFunction,
    call: &FrontendExpression,
    callee: &FrontendFunction,
    receiver: Option<ValueId>,
) -> Result<(), String> {
    if callee.is_async {
        return Err(format!(
            "no se puede ejecutar '{}': async/cancelación no está modelado",
            callee.name
        ));
    }
    if !callee.generic_params.is_empty() {
        return Err(format!(
            "no se puede ejecutar '{}': genéricos sin especialización de layouts",
            callee.name
        ));
    }
    if !callee.ownership_checked {
        return Err(format!(
            "callee '{}' no tiene hecho de ownership verificado",
            callee.name
        ));
    }
    let FrontendExpressionKind::Call {
        arguments,
        argument_modes,
        expected_argument_types,
        receiver_mode,
        ..
    } = &call.kind
    else {
        return Err("Invoke no referencia una expresión Call".into());
    };
    if arguments.len() != argument_modes.len() || arguments.len() != expected_argument_types.len() {
        return Err(format!(
            "metadata de argumentos incompleta en ValueId {}",
            call.id.0
        ));
    }

    let offset = usize::from(receiver.is_some());
    if callee.params.len() != arguments.len() + offset {
        return Err(format!(
            "la llamada a '{}' pasa {} parámetros, pero la firma requiere {}",
            callee.name,
            arguments.len() + offset,
            callee.params.len()
        ));
    }

    if let Some(receiver) = receiver {
        let parameter = callee
            .params
            .first()
            .ok_or_else(|| format!("el método '{}' no declara self", callee.name))?;
        let declaration = local_declaration(callee, parameter.local)?;
        let expression = caller
            .expressions
            .get(receiver.0 as usize)
            .filter(|expression| expression.id == receiver)
            .ok_or_else(|| "receptor ausente al validar método".to_string())?;
        if declaration.name != "self"
            || Some(parameter.mode) != *receiver_mode
            || declaration.ty != expression.ty
        {
            return Err(format!(
                "tipo o modo del receptor incompatible en '{}'",
                callee.name
            ));
        }
    } else if receiver_mode.is_some() {
        return Err(format!(
            "la llamada directa a '{}' declara receptor inesperado",
            callee.name
        ));
    }

    for (index, argument) in arguments.iter().enumerate() {
        let parameter = &callee.params[index + offset];
        let declaration = local_declaration(callee, parameter.local)?;
        let expression = caller
            .expressions
            .get(argument.0 as usize)
            .filter(|expression| expression.id == *argument)
            .ok_or_else(|| format!("argumento ValueId {} inexistente", argument.0))?;
        if parameter.mode != argument_modes[index]
            || declaration.ty != expected_argument_types[index]
            || expression.ty != expected_argument_types[index]
        {
            return Err(format!(
                "tipo o modo del argumento {} incompatible con '{}'",
                index, callee.name
            ));
        }
    }
    if call.ty != callee.return_type {
        return Err(format!(
            "tipo de resultado de la llamada a '{}' no coincide con su firma",
            callee.name
        ));
    }
    Ok(())
}

struct PreparedCalleeFrame {
    slots: DropPathSlots,
    owners: BTreeMap<PlacePath, DropOwnerId>,
    receiver_owner: Option<DropOwnerId>,
    receiver_child_owners: DropOwnerPathIds,
    argument_owners: Vec<(usize, DropOwnerId)>,
    argument_child_owners: DropArgumentOwnerPathIds,
}

fn prepare_callee_frame(
    caller: &FrontendFunction,
    call: &FrontendExpression,
    callee: &FrontendFunction,
    receiver: Option<ValueId>,
    mut transfers: PendingCallTransfers,
    state: &mut ExecutionState,
) -> Result<PreparedCalleeFrame, String> {
    validate_call_shape(caller, call, callee, receiver)?;
    let mut slots = empty_frame_slots(callee);
    let mut owners = BTreeMap::new();
    let mut receiver_owner = None;
    let mut receiver_child_owners = Vec::new();
    let mut argument_owners = Vec::new();
    let mut argument_child_owners = Vec::new();
    let offset = usize::from(receiver.is_some());

    for (index, parameter) in callee.params.iter().enumerate() {
        let declaration = local_declaration(callee, parameter.local)?;
        let transfer = if receiver.is_some() && index == 0 {
            transfers.receiver.take()
        } else {
            transfers.arguments.remove(&(index - offset))
        };

        if declaration.ty.is_resource() && parameter.mode != ParamMode::Own {
            return Err(format!(
                "el harness no representa préstamos de recursos entre frames: '{}.{}'",
                callee.name, declaration.name
            ));
        }
        if parameter.mode == ParamMode::Own && declaration.ty.is_resource() {
            let pending = transfer.ok_or_else(|| {
                format!(
                    "falta transferencia own para '{}.{}'",
                    callee.name, declaration.name
                )
            })?;
            let id = pending_root_identity(&pending)?;
            let child_ids = pending_child_identities(&pending);
            install_pending(
                pending,
                &PlacePath::root(parameter.local),
                &mut slots,
                &mut owners,
                state,
            )?;
            if receiver.is_some() && index == 0 {
                receiver_owner = Some(id);
                receiver_child_owners = child_ids;
            } else {
                argument_owners.push((index - offset, id));
                argument_child_owners.push((index - offset, child_ids));
            }
        } else if transfer.is_some() {
            return Err(format!(
                "Move recibido por parámetro no propietario '{}.{}'",
                callee.name, declaration.name
            ));
        }
    }
    if transfers.receiver.is_some() || !transfers.arguments.is_empty() {
        return Err(format!(
            "la llamada a '{}' contiene transferencias own fuera de su firma",
            callee.name
        ));
    }
    Ok(PreparedCalleeFrame {
        slots,
        owners,
        receiver_owner,
        receiver_child_owners,
        argument_owners,
        argument_child_owners,
    })
}

fn finish_frame(
    function: &FrontendFunction,
    exit: DropPathExit,
    mut outgoing: Vec<PendingValue>,
    owners: &BTreeMap<PlacePath, DropOwnerId>,
    pending_local: &[(PlacePath, PendingValue)],
    pending_calls: &BTreeMap<ValueId, PendingCallTransfers>,
) -> Result<FrameOutcome, String> {
    if !pending_local.is_empty() || !pending_calls.is_empty() {
        return Err(format!(
            "la función '{}' termina con transferencias sin consumir",
            function.name
        ));
    }
    if !owners.is_empty() {
        return Err(format!(
            "la función '{}' termina con {} propietarios locales vivos",
            function.name,
            owners.len()
        ));
    }
    let returns_owner = function.return_type.is_resource()
        && matches!(exit, DropPathExit::Return | DropPathExit::Propagate);
    if returns_owner {
        if outgoing.len() != 1 {
            return Err(format!(
                "'{}' debe transferir exactamente un propietario al salir; encontró {}",
                function.name,
                outgoing.len()
            ));
        }
        return Ok(FrameOutcome {
            exit,
            returned: outgoing.pop(),
        });
    }
    if !outgoing.is_empty() {
        return Err(format!(
            "'{}' transfirió un propietario pero su retorno no lo posee",
            function.name
        ));
    }
    Ok(FrameOutcome {
        exit,
        returned: None,
    })
}

enum UnwindCleanupTarget {
    Local(LocalId),
    Pending(PendingValue),
}

struct UnwindCleanup {
    order: DropOwnerId,
    target: UnwindCleanupTarget,
}

fn execute_typed_drop<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    ty: &Type,
    value: DropValue,
) -> Result<(), String> {
    let root = layout_type_from_ir_type(ty)?;
    match context.plans.get(&root) {
        Some(plan) => {
            if plan.root != root || !plan.is_fully_executable() {
                return Err(format!("DropGluePlan inválido o diferido para {:?}", root));
            }
            execute_drop_glue(plan, value, context.runtime)
        }
        None if drop_value_contains_owner(&value) => Err(format!(
            "el valor instrumentado de tipo {:?} contiene un recurso, pero falta su DropGluePlan",
            root
        )),
        None => Ok(()),
    }
}

fn destroy_pending_during_unwind<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    pending: PendingValue,
) -> Result<(), String> {
    let PendingValue {
        ty, value, owners, ..
    } = pending;
    for id in owners.values() {
        if !context.state.in_transit.remove(id) {
            return Err(format!(
                "el propietario {:?} no estaba en tránsito al limpiar una transferencia durante unwind",
                id
            ));
        }
        if !context.state.destroyed.insert(*id) {
            return Err(format!("doble destrucción durante unwind para {:?}", id));
        }
    }
    execute_typed_drop(context, &ty, value)
}

/// Cleans all remaining owned values in one caller/callee frame. Entries are
/// processed by descending owner ID, which follows the concrete acquisition
/// order even when a moved argument was still waiting in a pending call.
fn unwind_frame<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    slots: &mut DropPathSlots,
    owners: &mut BTreeMap<PlacePath, DropOwnerId>,
    pending_local: &mut Vec<(PlacePath, PendingValue)>,
    pending_calls: &mut BTreeMap<ValueId, PendingCallTransfers>,
    outgoing: &[PendingValue],
) -> Result<(), String> {
    if !outgoing.is_empty() {
        return Err(format!(
            "la función '{}' alcanzó panic con propietarios preparados para retorno",
            function.name
        ));
    }

    let mut cleanup = Vec::new();
    for (place, pending) in pending_local.drain(..).rev() {
        let order = pending
            .owners
            .values()
            .copied()
            .max()
            .unwrap_or(DropOwnerId(0));
        cleanup.push(UnwindCleanup {
            order,
            target: UnwindCleanupTarget::Pending(pending),
        });
        let _ = place;
    }
    for (_, mut transfers) in std::mem::take(pending_calls).into_iter().rev() {
        for (_, pending) in std::mem::take(&mut transfers.arguments).into_iter().rev() {
            let order = pending
                .owners
                .values()
                .copied()
                .max()
                .unwrap_or(DropOwnerId(0));
            cleanup.push(UnwindCleanup {
                order,
                target: UnwindCleanupTarget::Pending(pending),
            });
        }
        if let Some(pending) = transfers.receiver.take() {
            let order = pending
                .owners
                .values()
                .copied()
                .max()
                .unwrap_or(DropOwnerId(0));
            cleanup.push(UnwindCleanup {
                order,
                target: UnwindCleanupTarget::Pending(pending),
            });
        }
    }

    for local in function.locals.iter().rev() {
        let place = PlacePath::root(local.id);
        let order = owners
            .iter()
            .filter(|(owner_place, _)| place_is_within(owner_place, &place))
            .map(|(_, id)| *id)
            .max();
        if let Some(order) = order {
            cleanup.push(UnwindCleanup {
                order,
                target: UnwindCleanupTarget::Local(local.id),
            });
        }
    }

    cleanup.sort_by_key(|entry| std::cmp::Reverse(entry.order));
    for item in cleanup {
        match item.target {
            UnwindCleanupTarget::Pending(pending) => {
                destroy_pending_during_unwind(context, pending)?;
            }
            UnwindCleanupTarget::Local(local) => {
                let place = PlacePath::root(local);
                let declaration = local_declaration(function, local)?;
                let slot = slots.get_mut(&local).ok_or_else(|| {
                    format!(
                        "falta el slot LocalId {} al limpiar el frame '{}' durante unwind",
                        local.0, function.name
                    )
                })?;
                let value = take_drop_value_at_path(slot, &[])?.ok_or_else(|| {
                    format!(
                        "el frame '{}' conserva identidad de propietario para LocalId {} sin valor vivo",
                        function.name, local.0
                    )
                })?;
                context.state.mark_destroyed(&place, owners)?;
                execute_typed_drop(context, &declaration.ty, value)?;
            }
        }
    }

    if !owners.is_empty() {
        return Err(format!(
            "el unwind de '{}' dejó {} identidades de propietario locales sin destruir",
            function.name,
            owners.len()
        ));
    }
    context.state.unwound_frames.push(function.name.clone());
    Ok(())
}

fn execute_frame<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    depth: usize,
    mut slots: DropPathSlots,
    mut owners: BTreeMap<PlacePath, DropOwnerId>,
) -> Result<FrameOutcome, String> {
    if depth > MAX_CALL_DEPTH {
        return Err(format!(
            "la ejecución excedió el límite de profundidad de llamadas ({MAX_CALL_DEPTH})"
        ));
    }
    context.state.max_call_depth = context.state.max_call_depth.max(depth);
    if !function.ownership_checked {
        return Err(format!(
            "la función '{}' no tiene hecho de ownership verificado",
            function.name
        ));
    }
    ownership_cfg::verify(function, &function.ownership_cfg).map_err(|errors| {
        format!(
            "CFG de '{}' no verificado: {}",
            function.name,
            errors.join("; ")
        )
    })?;

    let path = context
        .paths
        .get(&function.name)
        .ok_or_else(|| format!("falta la ruta CFG seleccionada para '{}'", function.name))?;
    let cfg = &function.ownership_cfg;
    if path.is_empty() || path[0] != cfg.entry {
        return Err(format!(
            "la ruta de '{}' debe comenzar en su bloque entry",
            function.name
        ));
    }

    let mut pending_local: Vec<(PlacePath, PendingValue)> = Vec::new();
    let mut pending_calls: BTreeMap<ValueId, PendingCallTransfers> = BTreeMap::new();
    let mut outgoing = Vec::new();

    for (position, block_id) in path.iter().copied().enumerate() {
        let block = cfg
            .blocks
            .get(block_id as usize)
            .filter(|block| block.id == block_id)
            .ok_or_else(|| {
                format!(
                    "la ruta de '{}' referencia el bloque inexistente {}",
                    function.name, block_id
                )
            })?;

        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            match instruction {
                OwnershipInstruction::Event(OwnershipEvent::Move { place }) => {
                    let pending =
                        take_pending(function, place, &mut slots, &mut owners, context.state)?;
                    match infer_drop_path_move_destination(
                        function,
                        block,
                        instruction_index,
                        place,
                    ) {
                        Some(DropPathDestination::Place(destination)) => {
                            if crate::drop_glue::drop_path_places_overlap(place, &destination) {
                                return Err(format!(
                                    "Move solapado en '{}': {:?} -> {:?}",
                                    function.name, place, destination
                                ));
                            }
                            pending_local.push((destination, pending));
                        }
                        Some(DropPathDestination::CallArgument { call, index }) => {
                            let transfer = pending_calls.entry(call).or_default();
                            if transfer.arguments.insert(index, pending).is_some() {
                                return Err(format!(
                                    "argumento own {} duplicado en Invoke ValueId {}",
                                    index, call.0
                                ));
                            }
                        }
                        Some(DropPathDestination::CallReceiver { call }) => {
                            let transfer = pending_calls.entry(call).or_default();
                            if transfer.receiver.replace(pending).is_some() {
                                return Err(format!(
                                    "receptor own duplicado en Invoke ValueId {}",
                                    call.0
                                ));
                            }
                        }
                        Some(DropPathDestination::Return | DropPathDestination::Propagate) => {
                            outgoing.push(pending);
                        }
                        None => {
                            return Err(format!(
                                "Move de {:?} en '{}' no tiene destino verificable",
                                place, function.name
                            ));
                        }
                    }
                }
                OwnershipInstruction::Event(OwnershipEvent::Init { place }) => {
                    if let Some(index) = pending_local
                        .iter()
                        .rposition(|(destination, _)| destination == place)
                    {
                        let (destination, pending) = pending_local.remove(index);
                        install_pending(
                            pending,
                            &destination,
                            &mut slots,
                            &mut owners,
                            context.state,
                        )?;
                    }
                }
                OwnershipInstruction::Event(OwnershipEvent::Drop { place, ty }) => {
                    let slot = slots.get_mut(&place.local).ok_or_else(|| {
                        format!(
                            "falta el slot para Drop LocalId {} en '{}'",
                            place.local.0, function.name
                        )
                    })?;
                    let Some(value) = take_drop_value_at_path(slot, &place.projections)? else {
                        if owners
                            .keys()
                            .any(|owner_place| place_is_within(owner_place, place))
                        {
                            return Err(format!(
                                "Drop condicional de {:?} dejó identidades de propietario huérfanas",
                                place
                            ));
                        }
                        continue;
                    };

                    context.state.mark_destroyed(place, &mut owners)?;
                    execute_typed_drop(context, ty, value)?;
                }
                OwnershipInstruction::Event(_) => {}
                // El Move + Init anteriores preparan el slot; BindPattern
                // documenta la transferencia que el executor ya registró.
                OwnershipInstruction::Operation(OwnershipOperation::BindPattern { .. }) => {}
                OwnershipInstruction::Operation(OwnershipOperation::Invoke { call }) => {
                    let expression = function
                        .expressions
                        .get(call.0 as usize)
                        .filter(|expression| expression.id == *call)
                        .ok_or_else(|| {
                            format!("Invoke ValueId {} no existe en '{}'", call.0, function.name)
                        })?;
                    let (callee, receiver) =
                        resolve_function(context.module, function, expression)?;
                    let transfers = pending_calls.remove(call).unwrap_or_default();
                    let prepared = prepare_callee_frame(
                        function,
                        expression,
                        callee,
                        receiver,
                        transfers,
                        context.state,
                    )?;
                    let PreparedCalleeFrame {
                        slots: callee_slots,
                        owners: callee_owners,
                        receiver_owner,
                        receiver_child_owners,
                        argument_owners,
                        argument_child_owners,
                    } = prepared;

                    let trace_index = context.state.calls.len();
                    context.state.calls.push(DropCallTrace {
                        caller: function.name.clone(),
                        call: *call,
                        callee: callee.name.clone(),
                        receiver_owner,
                        receiver_child_owners,
                        argument_owners,
                        argument_child_owners,
                        returned_owner: None,
                        returned_child_owners: Vec::new(),
                    });

                    let outcome =
                        execute_frame(context, callee, depth + 1, callee_slots, callee_owners)?;
                    if outcome.exit == DropPathExit::Unreachable {
                        unwind_frame(
                            context,
                            function,
                            &mut slots,
                            &mut owners,
                            &mut pending_local,
                            &mut pending_calls,
                            &outgoing,
                        )?;
                        return Ok(FrameOutcome {
                            exit: DropPathExit::Unreachable,
                            returned: None,
                        });
                    }

                    let call_returns_owner = expression.ty.is_resource();
                    if outcome.returned.is_some() != call_returns_owner {
                        return Err(format!(
                            "el resultado de '{}' no coincide con el ownership de la expresión de llamada",
                            callee.name
                        ));
                    }
                    if let Some(returned) = outcome.returned {
                        let id = pending_root_identity(&returned)?;
                        let child_ids = pending_child_identities(&returned);
                        let temporary = function.temporary_values.iter()
                            .find(|(value, _)| *value == *call)
                            .map(|(_, local)| *local)
                            .ok_or_else(|| format!(
                                "la llamada propietaria ValueId {} no tiene slot temporal de resultado",
                                call.0
                            ))?;
                        let destination = PlacePath::root(temporary);
                        let declaration = local_declaration(function, temporary)?;
                        if !declaration.ty.is_resource() || declaration.ty != expression.ty {
                            return Err(format!(
                                "el slot temporal de ValueId {} no conserva el tipo propietario del resultado",
                                call.0
                            ));
                        }
                        install_pending(
                            returned,
                            &destination,
                            &mut slots,
                            &mut owners,
                            context.state,
                        )?;
                        context.state.calls[trace_index].returned_owner = Some(id);
                        context.state.calls[trace_index].returned_child_owners = child_ids;
                    }
                }
                OwnershipInstruction::Operation(
                    OwnershipOperation::Declare { .. }
                    | OwnershipOperation::AssignLocal { .. }
                    | OwnershipOperation::AssignPlace { .. }
                    | OwnershipOperation::Evaluate(_),
                ) => {}
            }
        }

        let terminal = match &block.terminator {
            OwnershipTerminator::Return(_) => Some(DropPathExit::Return),
            OwnershipTerminator::Propagate { .. } => Some(DropPathExit::Propagate),
            OwnershipTerminator::Unreachable => Some(DropPathExit::Unreachable),
            _ => None,
        };
        if let Some(exit) = terminal {
            if position + 1 != path.len() {
                return Err(format!(
                    "la ruta de '{}' continúa después del terminador del bloque {}",
                    function.name, block_id
                ));
            }
            if exit == DropPathExit::Unreachable {
                unwind_frame(
                    context,
                    function,
                    &mut slots,
                    &mut owners,
                    &mut pending_local,
                    &mut pending_calls,
                    &outgoing,
                )?;
            }
            return finish_frame(
                function,
                exit,
                outgoing,
                &owners,
                &pending_local,
                &pending_calls,
            );
        }

        let next = path.get(position + 1).copied().ok_or_else(|| {
            format!(
                "la ruta de '{}' termina antes del terminador del bloque {}",
                function.name, block_id
            )
        })?;
        let valid_edge = match &block.terminator {
            OwnershipTerminator::Jump(target) => *target == next,
            OwnershipTerminator::Branch {
                then_block,
                else_block,
                ..
            } => *then_block == next || *else_block == next,
            OwnershipTerminator::Match {
                arms, otherwise, ..
            } => *otherwise == next || arms.iter().any(|(_, target)| *target == next),
            OwnershipTerminator::ForNext { body, exit, .. } => *body == next || *exit == next,
            OwnershipTerminator::Try { success, error, .. } => *success == next || *error == next,
            OwnershipTerminator::Return(_)
            | OwnershipTerminator::Propagate { .. }
            | OwnershipTerminator::Unreachable => false,
        };
        if !valid_edge {
            return Err(format!(
                "arista {} -> {} no corresponde al terminador de '{}'",
                block_id, next, function.name
            ));
        }
    }

    Err(format!(
        "la ruta de '{}' no alcanzó un terminador",
        function.name
    ))
}

/// Runs a selected CFG path per function and orchestrates direct Vega calls,
/// own arguments, owned returns, and recursive Drop glue. Branch choices are
/// supplied by the caller; this function does not evaluate conditions.
pub fn execute_verified_drop_program_path(
    module: &FrontendModule,
    entry: &str,
    entry_slots: DropPathSlots,
    paths: &DropProgramPaths,
    plans: &BTreeMap<LayoutType, DropGluePlan>,
    runtime: &mut impl DropRuntime,
) -> Result<DropProgramResult, String> {
    let mut matches = module
        .functions
        .iter()
        .filter(|function| function.name == entry);
    let function = matches
        .next()
        .ok_or_else(|| format!("no existe la función de entrada Vega '{}'", entry))?;
    if matches.next().is_some() {
        return Err(format!("la función de entrada '{}' es ambigua", entry));
    }

    let mut slots = empty_frame_slots(function);
    for (local, value) in entry_slots {
        let declaration = local_declaration(function, local)?;
        if !function
            .params
            .iter()
            .any(|parameter| parameter.local == local && parameter.mode == ParamMode::Own)
        {
            return Err(format!(
                "LocalId {} no es un parámetro own de entrada",
                local.0
            ));
        }
        if declaration.ty.is_resource() && value.is_none() {
            return Err(format!(
                "falta el valor instrumentado del parámetro own '{}.{}'",
                function.name, declaration.name
            ));
        }
        slots.insert(local, value);
    }

    for parameter in &function.params {
        let declaration = local_declaration(function, parameter.local)?;
        if parameter.mode == ParamMode::Own
            && declaration.ty.is_resource()
            && slots.get(&parameter.local).is_none_or(Option::is_none)
        {
            return Err(format!(
                "falta el valor instrumentado del parámetro own '{}.{}'",
                function.name, declaration.name
            ));
        }
    }

    let mut state = ExecutionState::default();
    let mut owners = BTreeMap::new();
    for (local, value) in &slots {
        if let Some(value) = value {
            state.register_owner_tree(&PlacePath::root(*local), value, &mut owners);
        }
    }

    let outcome = {
        let mut context = ExecutionContext {
            module,
            paths,
            plans,
            runtime,
            state: &mut state,
        };
        execute_frame(&mut context, function, 1, slots, owners)?
    };

    let returned = match outcome.returned {
        Some(value) => {
            let identity = pending_root_identity(&value)?;
            state.escape_returned(&value)?;
            let child_identities = value
                .owners
                .iter()
                .filter(|(path, _)| !path.is_empty())
                .map(|(path, id)| (path.clone(), *id))
                .collect::<Vec<_>>();
            Some(DropProgramOwnedValue {
                identity,
                value: value.value,
                child_identities,
            })
        }
        None => None,
    };

    let returned_identity_count = returned
        .as_ref()
        .map_or(0, |value| 1 + value.child_identities.len());
    if state.escaped.len() != returned_identity_count {
        return Err("las identidades escapadas no coinciden con el propietario retornado".into());
    }
    if !state.in_transit.is_empty() {
        return Err(format!(
            "la ejecución terminó con {} propietarios en tránsito sin titular",
            state.in_transit.len()
        ));
    }
    if !state.active.is_empty() {
        return Err(format!(
            "la ejecución terminó con {} propietarios vivos sin Drop ni retorno",
            state.active.len()
        ));
    }

    Ok(DropProgramResult {
        exit: outcome.exit,
        returned,
        calls: state.calls,
        destroyed_owners: state.destroyed.into_iter().collect(),
        unwound_frames: state.unwound_frames,
        max_call_depth: state.max_call_depth,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drop_glue::{verify_type_layouts, ContainerKind};
    use crate::ownership_cfg::OwnershipCfg;
    use crate::verified_ir::{
        DestructorContract, FrontendAccess, FrontendExpression, FrontendLocal, FrontendParameter,
        FrontendStatement, FrontendStatementKind, FrontendTypeLayout, FrontendTypeLayoutKind,
    };

    #[derive(Default)]
    struct CountingRuntime {
        dropped: Vec<u64>,
    }

    impl DropRuntime for CountingRuntime {
        fn drop_string(&mut self, _value: String) {}
        fn drop_external(&mut self, symbol: &str, handle: u64) {
            assert_eq!(symbol, "vega_probe_Token_drop");
            self.dropped.push(handle);
        }
        fn drop_rust_native(&mut self, type_path: &str, _handle: u64) {
            panic!("destructor Rust inesperado: {type_path}");
        }
        fn drop_builtin_handle(&mut self, name: &str, _handle: u64) {
            panic!("handle builtin inesperado: {name}");
        }
        fn release_container(&mut self, _kind: ContainerKind, _elements: usize) {}
    }

    fn token_layout() -> FrontendTypeLayout {
        FrontendTypeLayout {
            name: "Token".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::C {
                    symbol: "vega_probe_Token_drop".into(),
                },
            },
        }
    }

    fn token_plan() -> (LayoutType, DropGluePlan) {
        let verified = verify_type_layouts(&[token_layout()]).expect("layout Token verificable");
        let ty = LayoutType::Named {
            name: "Token".into(),
            args: Vec::new(),
        };
        let plan = DropGluePlan::build(&verified, ty.clone())
            .expect("plan construible")
            .expect("Token requiere Drop");
        (ty, plan)
    }

    #[test]
    fn drop_rejects_a_second_destruction_of_the_same_place() {
        let mut state = ExecutionState::default();
        let place = PlacePath {
            local: LocalId(0),
            projections: Vec::new(),
        };
        let value = DropValue::External(77);
        let mut owners = BTreeMap::new();

        state.register_owner_tree(&place, &value, &mut owners);
        state
            .mark_destroyed(&place, &mut owners)
            .expect("el primer Drop consume el propietario activo");

        let error = state
            .mark_destroyed(&place, &mut owners)
            .expect_err("el segundo Drop debe rechazarse");
        assert!(error.contains("Drop sin propietario activo"));
        assert_eq!(state.destroyed.len(), 1);
    }

    fn local(id: u32, name: &str, ty: Type, parameter: Option<ParamMode>) -> FrontendLocal {
        FrontendLocal {
            id: LocalId(id),
            name: name.into(),
            ty,
            mutable: true,
            parameter,
        }
    }

    fn function(
        name: &str,
        params: Vec<FrontendParameter>,
        return_type: Type,
        locals: Vec<FrontendLocal>,
        expressions: Vec<FrontendExpression>,
        body: Vec<FrontendStatement>,
        temporary_values: Vec<(ValueId, LocalId)>,
    ) -> FrontendFunction {
        FrontendFunction {
            name: name.into(),
            params,
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type,
            return_origin: None,
            locals,
            expressions,
            temporary_values,
            body,
            ownership_cfg: OwnershipCfg::default(),
            ownership_checked: true,
        }
    }

    fn local_owner_expression(id: u32, local: u32) -> FrontendExpression {
        FrontendExpression {
            id: ValueId(id),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Local(LocalId(local)),
        }
    }

    fn lower_all(mut functions: Vec<FrontendFunction>) -> Vec<FrontendFunction> {
        let signatures = functions.clone();
        for function in &mut functions {
            function.ownership_cfg = ownership_cfg::lower_function(function, &signatures, &[])
                .expect("CFG ownership válido");
        }
        functions
    }

    fn module(functions: Vec<FrontendFunction>) -> FrontendModule {
        FrontendModule {
            functions,
            declarations: Vec::new(),
            layouts: vec![token_layout()],
            borrow_contracts: Vec::new(),
            external_calls: Vec::new(),
            external_generics: Vec::new(),
            from_conversions: Vec::new(),
            monomorphized_instances: Vec::new(),
        }
    }

    fn selected_paths(functions: &[FrontendFunction]) -> DropProgramPaths {
        functions
            .iter()
            .map(|function| {
                assert_eq!(function.ownership_cfg.blocks.len(), 1);
                (function.name.clone(), vec![function.ownership_cfg.entry])
            })
            .collect()
    }

    #[test]
    fn own_call_runs_callee_and_drops_transferred_owner_once() {
        let callee = function(
            "consume",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );

        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("consume".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let caller = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0), call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(1)),
            }],
            Vec::new(),
        );

        let functions = lower_all(vec![caller, callee]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(77)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("ejecución inter-función own");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.dropped, vec![77]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        assert_eq!(trace.caller, "entry");
        assert_eq!(trace.callee, "consume");
        assert_eq!(trace.argument_owners.len(), 1);
        assert_eq!(trace.argument_owners[0].0, 0);
        assert_eq!(trace.returned_owner, None);
        assert_eq!(result.destroyed_owners, vec![trace.argument_owners[0].1]);
    }

    #[test]
    fn returned_owner_keeps_identity_across_frames_and_drops_in_caller() {
        let callee = function(
            "relay",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Token".into()),
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0)],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(0))),
            }],
            Vec::new(),
        );

        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("relay".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let caller = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local(
                    0,
                    "source",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "destination", Type::Resource("Token".into()), None),
                local(2, "call_result", Type::Resource("Token".into()), None),
            ],
            vec![local_owner_expression(0, 0), call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Declare {
                    local: LocalId(1),
                    value: ValueId(1),
                },
            }],
            vec![(ValueId(1), LocalId(2))],
        );

        let functions = lower_all(vec![caller, callee]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(88)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("retorno y transferencia automática");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.dropped, vec![88]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        let argument_owner = trace.argument_owners[0].1;
        assert_eq!(trace.returned_owner, Some(argument_owner));
        assert_eq!(result.destroyed_owners, vec![argument_owner]);
        assert!(result.returned.is_none());
        assert_eq!(result.max_call_depth, 2);
    }

    #[test]
    fn chained_call_result_can_be_returned_through_an_intermediate_frame() {
        let identity = function(
            "identity",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Token".into()),
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0)],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(0))),
            }],
            Vec::new(),
        );

        let identity_call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("identity".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let relay = function(
            "relay",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Token".into()),
            vec![
                local(
                    0,
                    "token",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "identity_result", Type::Resource("Token".into()), None),
            ],
            vec![local_owner_expression(0, 0), identity_call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(1))),
            }],
            vec![(ValueId(1), LocalId(1))],
        );

        let relay_call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("relay".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let entry = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local(
                    0,
                    "source",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "destination", Type::Resource("Token".into()), None),
                local(2, "relay_result", Type::Resource("Token".into()), None),
            ],
            vec![local_owner_expression(0, 0), relay_call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Declare {
                    local: LocalId(1),
                    value: ValueId(1),
                },
            }],
            vec![(ValueId(1), LocalId(2))],
        );

        let functions = lower_all(vec![entry, relay, identity]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(109)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("la identidad debe sobrevivir a dos llamadas y dos retornos");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(result.max_call_depth, 3);
        assert_eq!(runtime.dropped, vec![109]);
        assert_eq!(result.calls.len(), 2);

        let owner = result.calls[0].argument_owners[0].1;
        assert_eq!(result.calls[1].argument_owners[0].1, owner);
        assert_eq!(result.calls[1].returned_owner, Some(owner));
        assert_eq!(result.calls[0].returned_owner, Some(owner));
        assert_eq!(result.destroyed_owners, vec![owner]);
        assert!(result.returned.is_none());
    }

    #[test]
    fn own_aggregate_call_return_preserves_nested_owner_identities() {
        let pair_layout = FrontendTypeLayout {
            name: "Pair".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![
                    crate::verified_ir::LayoutField {
                        name: "left".into(),
                        ty: LayoutType::Named {
                            name: "Token".into(),
                            args: Vec::new(),
                        },
                    },
                    crate::verified_ir::LayoutField {
                        name: "right".into(),
                        ty: LayoutType::Named {
                            name: "Token".into(),
                            args: Vec::new(),
                        },
                    },
                ],
            },
        };
        let verified = verify_type_layouts(&[token_layout(), pair_layout.clone()])
            .expect("Pair[Token] layouts verificables");
        let pair_type = LayoutType::Named {
            name: "Pair".into(),
            args: Vec::new(),
        };
        let pair_glue = DropGluePlan::build(&verified, pair_type.clone())
            .expect("plan recursivo de Pair")
            .expect("Pair contiene dos recursos");
        let plans = BTreeMap::from([(pair_type, pair_glue)]);

        let relay = function(
            "relay_pair",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Pair".into()),
            vec![local(
                0,
                "pair",
                Type::Resource("Pair".into()),
                Some(ParamMode::Own),
            )],
            vec![FrontendExpression {
                id: ValueId(0),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            }],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(0))),
            }],
            Vec::new(),
        );
        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Pair".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("relay_pair".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Pair".into())],
                receiver_mode: None,
            },
        };
        let entry = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local(
                    0,
                    "source",
                    Type::Resource("Pair".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "destination", Type::Resource("Pair".into()), None),
                local(2, "call_result", Type::Resource("Pair".into()), None),
            ],
            vec![
                FrontendExpression {
                    id: ValueId(0),
                    ty: Type::Resource("Pair".into()),
                    access: FrontendAccess::Own,
                    kind: FrontendExpressionKind::Local(LocalId(0)),
                },
                call,
            ],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Declare {
                    local: LocalId(1),
                    value: ValueId(1),
                },
            }],
            vec![(ValueId(1), LocalId(2))],
        );

        let functions = lower_all(vec![entry, relay]);
        let module = FrontendModule {
            functions,
            declarations: Vec::new(),
            layouts: vec![token_layout(), pair_layout],
            borrow_contracts: Vec::new(),
            external_calls: Vec::new(),
            external_generics: Vec::new(),
            from_conversions: Vec::new(),
            monomorphized_instances: Vec::new(),
        };
        let paths = selected_paths(&module.functions);
        let mut runtime = CountingRuntime::default();
        let value = DropValue::Struct(BTreeMap::from([
            ("left".into(), Some(Box::new(DropValue::External(211)))),
            ("right".into(), Some(Box::new(DropValue::External(212)))),
        ]));

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(value))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("el agregado y sus campos deben conservar identidad en el retorno");

        assert_eq!(runtime.dropped, vec![211, 212]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        let root_owner = trace.argument_owners[0].1;
        assert_eq!(root_owner, DropOwnerId(0));
        assert_eq!(trace.argument_child_owners.len(), 1);
        assert_eq!(trace.argument_child_owners[0].0, 0);
        let argument_children = &trace.argument_child_owners[0].1;
        assert_eq!(argument_children.len(), 2);
        assert_eq!(
            argument_children[0].0,
            vec![Projection::Field("left".into())],
        );
        assert_eq!(
            argument_children[1].0,
            vec![Projection::Field("right".into())],
        );
        assert_eq!(trace.returned_owner, Some(root_owner));
        assert_eq!(trace.returned_child_owners, *argument_children);
        assert_eq!(
            result.destroyed_owners,
            vec![root_owner, argument_children[0].1, argument_children[1].1],
        );
        assert_eq!(result.max_call_depth, 2);
    }

    #[test]
    fn own_method_receiver_moves_into_self_and_is_dropped_by_the_callee() {
        let method = function(
            "Token::consume",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "self",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );

        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Method {
                    receiver: ValueId(0),
                    name: "consume".into(),
                },
                arguments: Vec::new(),
                argument_modes: Vec::new(),
                expected_argument_types: Vec::new(),
                receiver_mode: Some(ParamMode::Own),
            },
        };
        let entry = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0), call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(1)),
            }],
            Vec::new(),
        );

        let functions = lower_all(vec![entry, method]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(111)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("el receptor own self debe transferirse al método");

        assert_eq!(runtime.dropped, vec![111]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        assert_eq!(trace.callee, "Token::consume");
        assert!(trace.argument_owners.is_empty());
        let owner = trace
            .receiver_owner
            .expect("el receptor conserva identidad");
        assert_eq!(result.destroyed_owners, vec![owner]);
    }

    #[test]
    fn panic_unwind_drops_live_owners_in_caller_frames_inner_to_outer() {
        let explode = function(
            "explode",
            Vec::new(),
            Type::Unit,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("explode".into()),
                arguments: Vec::new(),
                argument_modes: Vec::new(),
                expected_argument_types: Vec::new(),
                receiver_mode: None,
            },
        };
        let entry = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0), call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(1)),
            }],
            Vec::new(),
        );

        let mut functions = lower_all(vec![entry, explode]);
        let panicking = functions
            .iter_mut()
            .find(|function| function.name == "explode")
            .expect("función panic");
        panicking.ownership_cfg.blocks[0].terminator =
            crate::ownership_cfg::OwnershipTerminator::Unreachable;

        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(301)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("panic debe limpiar el frame caller");

        assert_eq!(result.exit, DropPathExit::Unreachable);
        assert_eq!(runtime.dropped, vec![301]);
        assert_eq!(result.unwound_frames, vec!["explode", "entry"]);
        assert_eq!(result.destroyed_owners.len(), 1);
        assert!(result.returned.is_none());
    }

    #[test]
    fn panic_unwind_destroys_pending_own_arguments_before_live_locals() {
        let explode = function(
            "explode",
            Vec::new(),
            Type::Resource("Token".into()),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let outer = function(
            "outer",
            vec![
                FrontendParameter {
                    local: LocalId(0),
                    mode: ParamMode::Own,
                },
                FrontendParameter {
                    local: LocalId(1),
                    mode: ParamMode::Own,
                },
            ],
            Type::Unit,
            vec![
                local(
                    0,
                    "first",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(
                    1,
                    "second",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
            ],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let explode_call = FrontendExpression {
            id: ValueId(2),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("explode".into()),
                arguments: Vec::new(),
                argument_modes: Vec::new(),
                expected_argument_types: Vec::new(),
                receiver_mode: None,
            },
        };
        let outer_call = FrontendExpression {
            id: ValueId(3),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("outer".into()),
                arguments: vec![ValueId(0), ValueId(2)],
                argument_modes: vec![ParamMode::Own, ParamMode::Own],
                expected_argument_types: vec![
                    Type::Resource("Token".into()),
                    Type::Resource("Token".into()),
                ],
                receiver_mode: None,
            },
        };
        let entry = function(
            "entry",
            vec![
                FrontendParameter {
                    local: LocalId(0),
                    mode: ParamMode::Own,
                },
                FrontendParameter {
                    local: LocalId(1),
                    mode: ParamMode::Own,
                },
            ],
            Type::Unit,
            vec![
                local(
                    0,
                    "first",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(
                    1,
                    "second",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(2, "$tmp_explode", Type::Resource("Token".into()), None),
            ],
            vec![
                local_owner_expression(0, 0),
                local_owner_expression(1, 1),
                explode_call,
                outer_call,
            ],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(3)),
            }],
            vec![(ValueId(2), LocalId(2))],
        );

        let mut functions = lower_all(vec![entry, outer, explode]);
        let panicking = functions
            .iter_mut()
            .find(|function| function.name == "explode")
            .expect("función panic");
        panicking.ownership_cfg.blocks[0].terminator =
            crate::ownership_cfg::OwnershipTerminator::Unreachable;

        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([
                (LocalId(0), Some(DropValue::External(401))),
                (LocalId(1), Some(DropValue::External(402))),
            ]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("unwind debe destruir pending own y locales vivos");

        assert_eq!(result.exit, DropPathExit::Unreachable);
        assert_eq!(runtime.dropped, vec![402, 401]);
        assert_eq!(result.unwound_frames, vec!["explode", "entry"]);
        assert_eq!(result.destroyed_owners.len(), 2);
    }

    #[test]
    fn generic_callee_is_rejected_until_its_layout_is_specialized() {
        let mut generic = function(
            "generic_consume",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "value",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        generic.generic_params.push("T".into());

        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("generic_consume".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let caller = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0), call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(1)),
            }],
            Vec::new(),
        );

        let functions = lower_all(vec![caller, generic]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let error = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(101)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect_err("no se debe adivinar una especialización genérica");
        assert!(error.contains("genéricos"));
        assert!(runtime.dropped.is_empty());
    }
}
