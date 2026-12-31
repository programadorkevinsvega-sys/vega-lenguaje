use std::collections::BTreeSet;

use super::cfg_successors::cfg_successors;
use super::event_use_def::event_use_def;
use super::graph_instruction::instruction_event;
use super::{LocalId, OwnershipCfg};

pub(super) fn compute_liveness(
    cfg: &OwnershipCfg,
) -> (Vec<BTreeSet<LocalId>>, Vec<BTreeSet<LocalId>>) {
    let successors = cfg_successors(cfg);
    let mut live_in = vec![BTreeSet::new(); cfg.blocks.len()];
    let mut live_out = vec![BTreeSet::new(); cfg.blocks.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.iter().rev() {
            let id = block.id as usize;
            let mut out = BTreeSet::new();
            for successor in successors.get(id).into_iter().flatten() {
                if let Some(next) = live_in.get(*successor as usize) {
                    out.extend(next.iter().copied());
                }
            }
            let mut input = out.clone();
            for instruction in block.instructions.iter().rev() {
                let Some(event) = instruction_event(instruction) else {
                    continue;
                };
                let (uses, defs) = event_use_def(event);
                for def in defs {
                    input.remove(&def);
                }
                input.extend(uses);
            }
            if out != live_out[id] || input != live_in[id] {
                live_out[id] = out;
                live_in[id] = input;
                changed = true;
            }
        }
    }
    (live_in, live_out)
}
