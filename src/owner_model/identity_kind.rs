fn expected_identity_kind(origin: &OwnerOrigin) -> OwnerIdentityKind {
    match origin {
        OwnerOrigin::OwnParameter { .. } => OwnerIdentityKind::Parameter,
        OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. } => OwnerIdentityKind::SsaValue,
        OwnerOrigin::VariantPayload { .. } | OwnerOrigin::GenericPayload { .. } => {
            OwnerIdentityKind::Projection
        }
        OwnerOrigin::LocalStorage { .. } => OwnerIdentityKind::LocalStorage,
    }
}
