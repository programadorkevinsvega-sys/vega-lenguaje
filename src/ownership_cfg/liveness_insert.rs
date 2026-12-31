use std::collections::{BTreeSet, VecDeque};

use super::cfg_liveness::compute_liveness;
use super::cfg_successors::cfg_successors;
use super::event_use_def::event_use_def;
use super::graph_instruction::instruction_event;
use super::{Builder, LoanId, OwnershipEvent, OwnershipInstruction, OwnershipTerminator};

impl<'a> Builder<'a> {
    pub(super) fn insert_last_use_end_borrows(&mut self) {
        let mut persistent_index = 0;
        while persistent_index < self.persistent_loans.len() {
            let persistent = self.persistent_loans[persistent_index].clone();
            persistent_index += 1;
            // EndBorrow insertados anteriormente pueden desplazar índices.
            // El inicio se vuelve a localizar por identidad estable del préstamo.
            let Some(start_index) =
                self.cfg
                    .blocks
                    .get(persistent.block as usize)
                    .and_then(|block| {
                        block.instructions.iter().position(|instruction| {
                            matches!(
                                instruction,
                                OwnershipInstruction::Event(
                                    OwnershipEvent::BorrowShared { loan, holder: Some(holder), .. }
                                    | OwnershipEvent::BorrowMut { loan, holder: Some(holder), .. }
                                ) if *loan == persistent.id && *holder == persistent.holder
                            )
                        })
                    })
            else {
                continue;
            };
            let live = compute_liveness(&self.cfg);
            let successors = cfg_successors(&self.cfg);
            let mut queue = VecDeque::from([(persistent.block, start_index + 1)]);
            let mut visited = BTreeSet::new();
            while let Some((block_id, first_event)) = queue.pop_front() {
                // La entrada 0 a un bloque por un backedge no equivale a la
                // visita inicial que comienza justo después de Borrow*.
                if !visited.insert((block_id, first_event)) {
                    continue;
                }
                let Some(instructions) = self
                    .cfg
                    .blocks
                    .get(block_id as usize)
                    .map(|block| block.instructions.clone())
                else {
                    continue;
                };
                if instructions.iter().skip(first_event).any(|instruction| {
                    matches!(
                        instruction,
                        OwnershipInstruction::Event(OwnershipEvent::EndBorrow { loan })
                            if *loan == persistent.id
                    )
                }) {
                    continue;
                }
                let has_conditional_end = instructions.iter().skip(first_event).any(|instruction| matches!(
                    instruction,
                    OwnershipInstruction::Event(OwnershipEvent::EndBorrowIfActive { loan }) if *loan == persistent.id
                ));
                let live_out = live.1.get(block_id as usize).cloned().unwrap_or_default();
                let mut live_after = live_out;
                let mut end_position = None;
                for index in (first_event..instructions.len()).rev() {
                    let Some(event) = instruction_event(&instructions[index]) else {
                        continue;
                    };
                    let (uses, defs) = event_use_def(event);
                    let is_new_borrow = matches!(
                        event,
                        OwnershipEvent::BorrowShared { holder: Some(holder), .. }
                            | OwnershipEvent::BorrowMut { holder: Some(holder), .. }
                            if *holder == persistent.holder
                    );
                    if defs.contains(&persistent.holder)
                        && !live_after.contains(&persistent.holder)
                        && !is_new_borrow
                    {
                        end_position = Some(index);
                        break;
                    }
                    if uses.contains(&persistent.holder) && !live_after.contains(&persistent.holder)
                    {
                        end_position = Some(index + 1);
                        break;
                    }
                    for def in defs {
                        live_after.remove(&def);
                    }
                    live_after.extend(uses);
                }

                if let Some(position) = end_position {
                    self.insert_end_borrow(block_id, position, persistent.id);
                    continue;
                }

                // Una liberación condicional de ámbito ya cierra este camino.
                // Aun así, el análisis busca primero el último uso anterior para
                // insertar un EndBorrow estricto tan pronto como deje de ser vivo.
                if has_conditional_end {
                    continue;
                }

                if block_id == persistent.block && !live_after.contains(&persistent.holder) {
                    self.insert_end_borrow(block_id, first_event, persistent.id);
                    continue;
                }

                if self.cfg.blocks.get(block_id as usize).is_some_and(|block| {
                    matches!(
                        &block.terminator,
                        OwnershipTerminator::Return(_)
                            | OwnershipTerminator::Propagate { .. }
                            | OwnershipTerminator::Unreachable
                    )
                }) {
                    self.insert_end_borrow(block_id, instructions.len(), persistent.id);
                    continue;
                }

                for successor in successors.get(block_id as usize).into_iter().flatten() {
                    let successor_live = live
                        .0
                        .get(*successor as usize)
                        .is_some_and(|set| set.contains(&persistent.holder));
                    if successor_live {
                        queue.push_back((*successor, 0));
                    } else {
                        self.split_edge_with_end_borrow(block_id, *successor, persistent.id);
                    }
                }
            }
        }
    }

    fn insert_end_borrow(&mut self, block: u32, position: usize, loan: LoanId) {
        // Un préstamo persistente puede existir solo en una rama o compartir
        // su obligación con IDs alias tras una unión. Su finalización por
        // liveness debe ser idempotente en esos caminos; EndBorrow estricto se
        // conserva para préstamos temporales y cierres explícitos.
        self.cfg.blocks[block as usize].instructions.insert(
            position,
            OwnershipInstruction::Event(OwnershipEvent::EndBorrowIfActive { loan }),
        );
    }

    pub(super) fn prune_unreachable_blocks(&mut self) {
        let successors = cfg_successors(&self.cfg);
        let mut reachable = BTreeSet::new();
        let mut queue = VecDeque::from([self.cfg.entry]);
        while let Some(block) = queue.pop_front() {
            if !reachable.insert(block) {
                continue;
            }
            if let Some(next) = successors.get(block as usize) {
                queue.extend(next.iter().copied());
            }
        }

        let mut remap = vec![None; self.cfg.blocks.len()];
        let mut kept = Vec::with_capacity(reachable.len());
        for block in &self.cfg.blocks {
            if reachable.contains(&block.id) {
                remap[block.id as usize] = Some(kept.len() as u32);
                kept.push(block.clone());
            }
        }

        for block in &mut kept {
            block.id = remap[block.id as usize].expect("bloque conservado tiene nuevo ID");
            match &mut block.terminator {
                OwnershipTerminator::Jump(target) => {
                    *target = remap[*target as usize].expect("destino de bloque alcanzable");
                }
                OwnershipTerminator::Branch {
                    then_block,
                    else_block,
                    ..
                } => {
                    *then_block = remap[*then_block as usize].expect("rama alcanzable");
                    *else_block = remap[*else_block as usize].expect("rama alcanzable");
                }
                OwnershipTerminator::Match {
                    arms, otherwise, ..
                } => {
                    for (_, target) in arms {
                        *target = remap[*target as usize].expect("brazo alcanzable");
                    }
                    *otherwise = remap[*otherwise as usize].expect("fallback alcanzable");
                }
                OwnershipTerminator::ForNext { body, exit, .. } => {
                    *body = remap[*body as usize].expect("cuerpo alcanzable");
                    *exit = remap[*exit as usize].expect("salida alcanzable");
                }
                OwnershipTerminator::Try { success, error, .. } => {
                    *success = remap[*success as usize].expect("éxito alcanzable");
                    *error = remap[*error as usize].expect("error alcanzable");
                }
                OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable => {}
            }
        }
        self.cfg.entry = remap[self.cfg.entry as usize].expect("entry permanece alcanzable");
        self.cfg.blocks = kept;
    }
}
