/// Runs a selected CFG path per function and orchestrates direct Vega calls,
/// own arguments, owned returns, and recursive Drop glue. Branch choices are
/// supplied by the caller; this function does not evaluate conditions.
use super::execute_frame::execute_frame;
use super::place_helpers::{empty_frame_slots, local_declaration, pending_root_identity};
use super::state::{
    DropProgramOwnedValue, DropProgramPaths, DropProgramResult, ExecutionContext, ExecutionState,
};
use crate::drop_glue::{DropGluePlan, DropPathSlots, DropRuntime};
use crate::ownership_cfg::PlacePath;
use crate::verified_ir::{FrontendModule, LayoutType, ParamMode};
use std::collections::BTreeMap;

pub(crate) fn execute_verified_drop_program_path(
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
