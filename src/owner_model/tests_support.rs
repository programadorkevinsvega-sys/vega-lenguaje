use super::super::{OwnerId, OwnerIdentityKind};

pub(super) fn owner(function: u32, index: u32) -> OwnerId {
    OwnerId {
        function,
        index,
        kind: OwnerIdentityKind::SsaValue,
    }
}
