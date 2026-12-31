use super::{OwnershipCfg, OwnershipTerminator};

pub(super) fn cfg_successors(cfg: &OwnershipCfg) -> Vec<Vec<u32>> {
    cfg.blocks
        .iter()
        .map(|block| match &block.terminator {
            OwnershipTerminator::Jump(target) => vec![*target],
            OwnershipTerminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![*then_block, *else_block],
            OwnershipTerminator::Match {
                arms, otherwise, ..
            } => {
                let mut targets: Vec<u32> = arms.iter().map(|(_, target)| *target).collect();
                targets.push(*otherwise);
                targets.sort_unstable();
                targets.dedup();
                targets
            }
            OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
            OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
            OwnershipTerminator::Return(_)
            | OwnershipTerminator::Propagate { .. }
            | OwnershipTerminator::Unreachable => Vec::new(),
        })
        .collect()
}
