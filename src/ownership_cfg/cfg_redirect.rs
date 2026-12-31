use super::OwnershipTerminator;

pub(super) fn redirect_edge(terminator: &mut OwnershipTerminator, old: u32, new: u32) {
    match terminator {
        OwnershipTerminator::Jump(target) if *target == old => *target = new,
        OwnershipTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            if *then_block == old {
                *then_block = new;
            }
            if *else_block == old {
                *else_block = new;
            }
        }
        OwnershipTerminator::Match {
            arms, otherwise, ..
        } => {
            for (_, target) in arms {
                if *target == old {
                    *target = new;
                }
            }
            if *otherwise == old {
                *otherwise = new;
            }
        }
        OwnershipTerminator::ForNext { body, exit, .. } => {
            if *body == old {
                *body = new;
            }
            if *exit == old {
                *exit = new;
            }
        }
        OwnershipTerminator::Try { success, error, .. } => {
            if *success == old {
                *success = new;
            }
            if *error == old {
                *error = new;
            }
        }
        _ => {}
    }
}
