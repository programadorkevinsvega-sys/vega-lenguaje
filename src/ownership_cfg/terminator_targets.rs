use super::OwnershipTerminator;

pub(super) fn terminator_targets(terminator: &OwnershipTerminator) -> Vec<u32> {
    match terminator {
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
            targets
        }
        OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
        OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
        OwnershipTerminator::Return(_)
        | OwnershipTerminator::Propagate { .. }
        | OwnershipTerminator::Unreachable => Vec::new(),
    }
}
