use std::collections::{BTreeMap, BTreeSet};

use super::{
    is_owned_value, location_for_place, location_for_value, owner_id, value_definition,
    variant_payload_types, OwnerDefinition, OwnerId, OwnerIdentityKind, OwnerLocation, OwnerOrigin,
};
use crate::ownership_cfg::{LoanId, OwnershipEvent, OwnershipInstruction, OwnershipOperation};
use crate::verified_ir::{
    FrontendExpressionKind, FrontendFunction, FrontendTypeLayout, LocalId, ParamMode,
};

type OwnerDefinitionsAndInit = (Vec<OwnerDefinition>, BTreeMap<(u32, usize), OwnerId>, u32);

pub(super) fn collect_definitions_and_init_owners(
    function: &FrontendFunction,
    function_index: u32,
) -> Result<OwnerDefinitionsAndInit, String> {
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

    Ok((definitions, init_owners, next_owner_index))
}

pub(super) fn collect_owner_local_refs(
    function: &FrontendFunction,
    function_index: u32,
    definitions: &mut Vec<OwnerDefinition>,
    mut next_owner_index: u32,
) -> Result<u32, String> {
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

    Ok(next_owner_index)
}

pub(super) fn collect_tracking(
    function: &FrontendFunction,
    layouts: &[FrontendTypeLayout],
    definitions: &[OwnerDefinition],
) -> Result<(BTreeSet<OwnerLocation>, BTreeSet<LoanId>), String> {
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
    Ok((tracked_locations, tracked_loans))
}
