pub(super) fn build_cfg(
    function: &Function,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<Vec<BlockId>>, Vec<Vec<BlockId>>, bool) {
    let count = function.blocks.len();
    let mut valid = true;
    let mut predecessors = vec![Vec::new(); count];
    let mut successors = vec![Vec::new(); count];

    for (index, block) in function.blocks.iter().enumerate() {
        if block.id.0 as usize != index {
            valid = false;
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "los bloques deben estar en orden denso: posición {} contiene BlockId {}",
                    index, block.id.0
                ),
            ));
        }

        let targets: Vec<BlockId> = match block.terminator {
            Terminator::Jump(target) => vec![target],
            Terminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![then_block, else_block],
            Terminator::Return(_) | Terminator::Unreachable => Vec::new(),
        };

        for target in targets {
            let Some(target_preds) = predecessors.get_mut(target.0 as usize) else {
                valid = false;
                diagnostics.push(Diagnostic::at(
                    function,
                    block.id,
                    None,
                    format!("salto a bloque inexistente {}", target.0),
                ));
                continue;
            };
            target_preds.push(block.id);
            successors[index].push(target);
        }
    }

    for preds in &mut predecessors {
        preds.sort();
        preds.dedup();
    }
    for succs in &mut successors {
        succs.sort();
        succs.dedup();
    }

    (predecessors, successors, valid)
}

pub(super) fn reachable_blocks(entry: BlockId, successors: &[Vec<BlockId>]) -> BTreeSet<BlockId> {
    let mut reachable = BTreeSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(entry);

    while let Some(block) = queue.pop_front() {
        if !reachable.insert(block) {
            continue;
        }
        if let Some(next) = successors.get(block.0 as usize) {
            queue.extend(next.iter().copied());
        }
    }
    reachable
}

pub(super) fn compute_dominators(
    entry: BlockId,
    predecessors: &[Vec<BlockId>],
    reachable: &BTreeSet<BlockId>,
) -> Vec<BTreeSet<BlockId>> {
    let mut dominators = vec![BTreeSet::new(); predecessors.len()];
    for block in reachable {
        if *block == entry {
            dominators[block.0 as usize].insert(entry);
        } else {
            dominators[block.0 as usize] = reachable.clone();
        }
    }

    let mut changed = true;
    while changed {
        changed = false;
        for block in reachable.iter().copied().filter(|block| *block != entry) {
            let preds = &predecessors[block.0 as usize];
            let mut next = if let Some(first) = preds.first() {
                dominators[first.0 as usize].clone()
            } else {
                BTreeSet::new()
            };
            for predecessor in preds.iter().skip(1) {
                next = next
                    .intersection(&dominators[predecessor.0 as usize])
                    .copied()
                    .collect();
            }
            next.insert(block);
            if next != dominators[block.0 as usize] {
                dominators[block.0 as usize] = next;
                changed = true;
            }
        }
    }
    dominators
}
use super::{BlockId, Diagnostic, Function, Terminator};
use std::collections::{BTreeSet, VecDeque};
