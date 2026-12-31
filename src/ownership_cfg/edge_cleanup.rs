use super::cfg_redirect::redirect_edge;
use super::{Builder, LoanId, OwnershipEvent, OwnershipInstruction, OwnershipTerminator};

impl<'a> Builder<'a> {
    pub(super) fn split_edge_with_end_borrow(&mut self, from: u32, to: u32, loan: LoanId) {
        if let Some(existing) = self.edge_cleanup_blocks.get(&(from, to)).copied() {
            self.cfg.blocks[existing as usize]
                .instructions
                .push(OwnershipInstruction::Event(OwnershipEvent::EndBorrow {
                    loan,
                }));
            return;
        }
        let id = self.new_block();
        self.cfg.blocks[id as usize]
            .instructions
            .push(OwnershipInstruction::Event(OwnershipEvent::EndBorrow {
                loan,
            }));
        self.cfg.blocks[id as usize].terminator = OwnershipTerminator::Jump(to);
        redirect_edge(&mut self.cfg.blocks[from as usize].terminator, to, id);
        self.edge_cleanup_blocks.insert((from, to), id);
    }
}
