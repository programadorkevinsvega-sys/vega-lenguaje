use std::collections::BTreeSet;

use super::{LocalId, OwnershipEvent};

pub(super) fn event_use_def(event: &OwnershipEvent) -> (BTreeSet<LocalId>, BTreeSet<LocalId>) {
    let mut uses = BTreeSet::new();
    let mut defs = BTreeSet::new();
    match event {
        OwnershipEvent::Init { place } => {
            defs.insert(place.local);
        }
        OwnershipEvent::Read { place }
        | OwnershipEvent::Move { place }
        | OwnershipEvent::AssumeVariant { place, .. } => {
            uses.insert(place.local);
        }
        OwnershipEvent::Drop { place, .. } => {
            uses.insert(place.local);
        }
        OwnershipEvent::BorrowShared { origin, holder, .. }
        | OwnershipEvent::BorrowMut { origin, holder, .. } => {
            uses.insert(origin.local);
            if let Some(holder) = holder {
                defs.insert(*holder);
            }
        }
        OwnershipEvent::EndBorrow { .. } | OwnershipEvent::EndBorrowIfActive { .. } => {}
    }
    (uses, defs)
}
