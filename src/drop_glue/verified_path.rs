use super::*;

/// Ejecuta los eventos Drop de una ruta concreta del CFG ya verificado.
/// path contiene los IDs de bloque realmente recorridos, comenzando por entry
/// y terminando en Return, Propagate o Unreachable. Cada arista se contrasta
/// con el terminador; no hay fallthrough implícito.
///
/// El harness ejecuta los eventos Drop y Move sobre valores instrumentados.
/// No emite código de producción ni sustituye el intérprete/backend. Rechaza
/// proyecciones dinámicas porque el CFG actual no codifica el índice concreto.
pub fn execute_verified_drop_path(
    function: &FrontendFunction,
    path: &[u32],
    slots: &mut DropPathSlots,
    plans: &BTreeMap<LayoutType, DropGluePlan>,
    runtime: &mut impl DropRuntime,
) -> Result<DropPathResult, String> {
    crate::ownership_cfg::verify(function, &function.ownership_cfg)
        .map_err(|errors| format!("CFG de ownership no verificado: {}", errors.join("; ")))?;

    let cfg = &function.ownership_cfg;
    if path.is_empty() || path[0] != cfg.entry {
        return Err("la ruta Drop debe comenzar en el bloque entry del CFG".into());
    }
    let mut transfers = Vec::new();
    let mut installed_transfers = Vec::new();
    let mut pending_transfers: Vec<(
        crate::ownership_cfg::PlacePath,
        crate::ownership_cfg::PlacePath,
        DropValue,
    )> = Vec::new();

    for (position, block_id) in path.iter().copied().enumerate() {
        let block = cfg
            .blocks
            .get(block_id as usize)
            .filter(|block| block.id == block_id)
            .ok_or_else(|| format!("ruta Drop referencia bloque inexistente {block_id}"))?;

        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            match instruction {
                crate::ownership_cfg::OwnershipInstruction::Event(
                    crate::ownership_cfg::OwnershipEvent::Move { place },
                ) => {
                    let slot = slots.get_mut(&place.local).ok_or_else(|| {
                        format!("falta el slot instrumentado para LocalId {}", place.local.0)
                    })?;
                    let value =
                        take_drop_value_at_path(slot, &place.projections)?.ok_or_else(|| {
                            format!(
                                "Move en bloque {} no encontró un valor vivo en LocalId {}",
                                block_id, place.local.0
                            )
                        })?;
                    match infer_drop_path_move_destination(
                        function,
                        block,
                        instruction_index,
                        place,
                    ) {
                        Some(DropPathDestination::Place(destination)) => {
                            if drop_path_places_overlap(place, &destination) {
                                return Err(format!(
                                    "Move en bloque {} tiene origen y destino solapados: {:?} -> {:?}",
                                    block_id, place, destination
                                ));
                            }
                            pending_transfers.push((place.clone(), destination, value));
                        }
                        destination => {
                            transfers.push(DropPathTransfer {
                                source: place.clone(),
                                destination,
                                value,
                            });
                        }
                    }
                }
                crate::ownership_cfg::OwnershipInstruction::Event(
                    crate::ownership_cfg::OwnershipEvent::Init { place },
                ) => {
                    if let Some(index) = pending_transfers
                        .iter()
                        .rposition(|(_, destination, _)| destination == place)
                    {
                        let (source, destination, value) = pending_transfers.remove(index);
                        let slot = slots.get_mut(&destination.local).ok_or_else(|| {
                            format!(
                                "falta el slot instrumentado del nuevo titular LocalId {}",
                                destination.local.0
                            )
                        })?;
                        put_drop_value_at_path(slot, &destination.projections, value)?;
                        installed_transfers.push(DropPathTransferRecord {
                            source,
                            destination,
                        });
                    }
                }
                crate::ownership_cfg::OwnershipInstruction::Event(
                    crate::ownership_cfg::OwnershipEvent::Drop { place, ty },
                ) => {
                    let slot = slots.get_mut(&place.local).ok_or_else(|| {
                        format!("falta el slot instrumentado para LocalId {}", place.local.0)
                    })?;
                    let Some(value) = take_drop_value_at_path(slot, &place.projections)? else {
                        continue;
                    };
                    let root = layout_type_from_ir_type(ty)?;
                    let plan = plans
                        .get(&root)
                        .ok_or_else(|| format!("falta DropGluePlan verificado para {:?}", root))?;
                    if plan.root != root || !plan.is_fully_executable() {
                        return Err(format!("DropGluePlan inválido o diferido para {:?}", root));
                    }
                    execute_drop_glue(plan, value, runtime)?;
                }
                crate::ownership_cfg::OwnershipInstruction::Event(_) => {}
                crate::ownership_cfg::OwnershipInstruction::Operation(_) => {}
            }
        }

        let terminal = match &block.terminator {
            crate::ownership_cfg::OwnershipTerminator::Return(_) => Some(DropPathExit::Return),
            crate::ownership_cfg::OwnershipTerminator::Propagate { .. } => {
                Some(DropPathExit::Propagate)
            }
            crate::ownership_cfg::OwnershipTerminator::Unreachable => {
                Some(DropPathExit::Unreachable)
            }
            _ => None,
        };

        if let Some(exit) = terminal {
            if position + 1 != path.len() {
                return Err(format!(
                    "la ruta continúa después del terminador del bloque {block_id}"
                ));
            }
            if !pending_transfers.is_empty() {
                return Err(format!(
                    "la ruta termina con {} transferencias locales sin instalar en su nuevo titular",
                    pending_transfers.len()
                ));
            }
            return Ok(DropPathResult {
                exit,
                transfers,
                installed_transfers,
            });
        }

        let next = path
            .get(position + 1)
            .copied()
            .ok_or_else(|| format!("la ruta termina antes del terminador del bloque {block_id}"))?;
        let valid_edge = match &block.terminator {
            crate::ownership_cfg::OwnershipTerminator::Jump(target) => *target == next,
            crate::ownership_cfg::OwnershipTerminator::Branch {
                then_block,
                else_block,
                ..
            } => *then_block == next || *else_block == next,
            crate::ownership_cfg::OwnershipTerminator::Match {
                arms, otherwise, ..
            } => *otherwise == next || arms.iter().any(|(_, target)| *target == next),
            crate::ownership_cfg::OwnershipTerminator::ForNext { body, exit, .. } => {
                *body == next || *exit == next
            }
            crate::ownership_cfg::OwnershipTerminator::Try { success, error, .. } => {
                *success == next || *error == next
            }
            crate::ownership_cfg::OwnershipTerminator::Return(_)
            | crate::ownership_cfg::OwnershipTerminator::Propagate { .. }
            | crate::ownership_cfg::OwnershipTerminator::Unreachable => false,
        };
        if !valid_edge {
            return Err(format!(
                "arista {block_id} -> {next} no corresponde al terminador CFG"
            ));
        }
    }

    Err("la ruta Drop no alcanzó una salida terminal".into())
}

pub(crate) fn drop_path_place_of(
    function: &FrontendFunction,
    value: crate::verified_ir::ValueId,
) -> Option<crate::ownership_cfg::PlacePath> {
    use crate::ownership_cfg::{PlacePath, Projection};
    use crate::verified_ir::FrontendExpressionKind;

    let expression = function
        .expressions
        .get(value.0 as usize)
        .filter(|expression| expression.id == value)?;
    match &expression.kind {
        FrontendExpressionKind::Local(local) => Some(PlacePath::root(*local)),
        FrontendExpressionKind::Field { base, name } => {
            let mut place = drop_path_place_of(function, *base)?;
            place.projections.push(Projection::Field(name.clone()));
            Some(place)
        }
        FrontendExpressionKind::Index { base, .. } => {
            let mut place = drop_path_place_of(function, *base)?;
            place.projections.push(Projection::DynamicIndex);
            Some(place)
        }
        _ => function
            .temporary_values
            .iter()
            .find(|(temporary, _)| *temporary == value)
            .map(|(_, local)| PlacePath::root(*local)),
    }
}
