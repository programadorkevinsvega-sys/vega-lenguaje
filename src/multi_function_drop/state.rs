use super::place_helpers::{drop_value_contains_owner, place_is_within};
use crate::drop_glue::{DropGluePlan, DropPathExit, DropRuntime, DropValue};
use crate::ownership_cfg::{PlacePath, Projection};
use crate::verified_ir::{FrontendModule, LayoutType, Type, ValueId};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MAX_CALL_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DropOwnerId(pub u64);

/// Owner identities for projections relative to a transferred aggregate.
pub(crate) type DropOwnerPathIds = Vec<(Vec<Projection>, DropOwnerId)>;

/// Nested owner identities grouped by positional call argument.
pub(crate) type DropArgumentOwnerPathIds = Vec<(usize, DropOwnerPathIds)>;

#[derive(Debug)]
pub(crate) struct DropProgramOwnedValue {
    pub(crate) identity: DropOwnerId,
    pub(crate) value: DropValue,
    pub(crate) child_identities: Vec<(Vec<Projection>, DropOwnerId)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DropCallTrace {
    pub(crate) caller: String,
    pub(crate) call: ValueId,
    pub(crate) callee: String,
    pub(crate) receiver_owner: Option<DropOwnerId>,
    pub(crate) receiver_child_owners: DropOwnerPathIds,
    pub(crate) argument_owners: Vec<(usize, DropOwnerId)>,
    pub(crate) argument_child_owners: DropArgumentOwnerPathIds,
    pub(crate) returned_owner: Option<DropOwnerId>,
    pub(crate) returned_child_owners: DropOwnerPathIds,
}

#[derive(Debug)]
pub(crate) struct DropProgramResult {
    pub(crate) exit: DropPathExit,
    pub(crate) returned: Option<DropProgramOwnedValue>,
    pub(crate) calls: Vec<DropCallTrace>,
    pub(crate) destroyed_owners: Vec<DropOwnerId>,
    /// Frames cleaned after a panic/Unreachable, ordered inner-most first.
    pub(crate) unwound_frames: Vec<String>,
    pub(crate) max_call_depth: usize,
}

pub(crate) type DropProgramPaths = BTreeMap<String, Vec<u32>>;

#[derive(Debug)]
pub(crate) struct PendingValue {
    pub(crate) source: PlacePath,
    pub(crate) ty: Type,
    pub(crate) value: DropValue,
    pub(crate) owners: BTreeMap<Vec<Projection>, DropOwnerId>,
}

#[derive(Default)]
pub(crate) struct PendingCallTransfers {
    pub(crate) receiver: Option<PendingValue>,
    pub(crate) arguments: BTreeMap<usize, PendingValue>,
}

pub(crate) struct FrameOutcome {
    pub(crate) exit: DropPathExit,
    pub(crate) returned: Option<PendingValue>,
}

pub(crate) struct ExecutionContext<'a, R: DropRuntime> {
    pub(crate) module: &'a FrontendModule,
    pub(crate) paths: &'a DropProgramPaths,
    pub(crate) plans: &'a BTreeMap<LayoutType, DropGluePlan>,
    pub(crate) runtime: &'a mut R,
    pub(crate) state: &'a mut ExecutionState,
}

#[derive(Default)]
pub(crate) struct ExecutionState {
    pub(crate) next_owner_id: u64,
    pub(crate) active: BTreeSet<DropOwnerId>,
    pub(crate) in_transit: BTreeSet<DropOwnerId>,
    pub(crate) destroyed: BTreeSet<DropOwnerId>,
    pub(crate) escaped: BTreeSet<DropOwnerId>,
    pub(crate) calls: Vec<DropCallTrace>,
    pub(crate) unwound_frames: Vec<String>,
    pub(crate) max_call_depth: usize,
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

    pub(super) fn register_owner_tree(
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
            | DropValue::Bool
            | DropValue::I64
            | DropValue::F64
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

    pub(super) fn take_owner_subtree(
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

    pub(super) fn install_owner_subtree(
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

    pub(super) fn mark_destroyed(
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

    pub(super) fn escape_returned(&mut self, value: &PendingValue) -> Result<(), String> {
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
