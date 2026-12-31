impl<'a> ScalarSsaLowerer<'a> {
    pub(crate) fn lower_terminator(
        &mut self,
        block: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) -> Terminator {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        match terminator {
            Term::Jump(target) => Terminator::Jump(BlockId(*target)),
            Term::Branch {
                condition,
                then_block,
                else_block,
            } => match self.lower_expression(block, None, *condition, output, cache) {
                Some(condition) => Terminator::Branch {
                    condition,
                    then_block: BlockId(*then_block),
                    else_block: BlockId(*else_block),
                },
                None => {
                    self.error(
                        Some(BlockId(block)),
                        None,
                        "Branch condition did not produce a scalar value",
                    );
                    Terminator::Unreachable
                }
            },
            Term::Return(value) => {
                let lowered = value
                    .and_then(|value| self.lower_expression(block, None, value, output, cache));
                if value.is_some() && lowered.is_none() {
                    self.error(
                        Some(BlockId(block)),
                        None,
                        "Return value did not produce a scalar value",
                    );
                }
                Terminator::Return(lowered)
            }
            Term::Unreachable => Terminator::Unreachable,
            Term::Match { .. }
            | Term::ForNext { .. }
            | Term::Try { .. }
            | Term::Propagate { .. } => {
                self.error(
                    Some(BlockId(block)),
                    None,
                    format!("terminator {:?} has no scalar SSA lowering", terminator),
                );
                Terminator::Unreachable
            }
        }
    }
}
use super::super::super::{BlockId, Instruction, Terminator, ValueId};
use super::BTreeMap;
use super::ScalarSsaLowerer;
