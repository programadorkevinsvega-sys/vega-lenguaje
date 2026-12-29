pub(super) fn owner_identity_manifest(resources: &crate::resource_ir::ResourceSsaModule) -> String {
    let entries: Vec<_> = resources
        .functions
        .iter()
        .flat_map(|function| {
            function
                .owner_model
                .definitions
                .iter()
                .map(move |definition| {
                    let kind = match definition.id.kind {
                        crate::owner_model::OwnerIdentityKind::Parameter => 0,
                        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
                        crate::owner_model::OwnerIdentityKind::Projection => 2,
                        crate::owner_model::OwnerIdentityKind::Phi => 3,
                        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
                    };
                    (definition.id.function, definition.id.index, kind)
                })
        })
        .collect();
    if entries.is_empty() {
        return String::new();
    }
    let mut output = String::from(
        "\n/* Canonical verified Vega OwnerId manifest; generated from Resource SSA. */\nstruct vega_owner_identity { unsigned int function; unsigned int index; unsigned int kind; };\nconst struct vega_owner_identity vega_owner_identity_manifest[] = {\n"
    );
    for (function, index, kind) in entries {
        output.push_str(&format!("    {{{function}u, {index}u, {kind}u}},\n"));
    }
    output.push_str("};\n");
    output
}
