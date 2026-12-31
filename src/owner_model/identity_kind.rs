use super::{OwnerIdentityKind, OwnerOrigin};

pub(super) fn expected_identity_kind(origin: &OwnerOrigin) -> OwnerIdentityKind {
    match origin {
        OwnerOrigin::OwnParameter { .. } => OwnerIdentityKind::Parameter,
        OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. } => OwnerIdentityKind::SsaValue,
        OwnerOrigin::LocalStorage { .. } => OwnerIdentityKind::LocalStorage,
    }
}
