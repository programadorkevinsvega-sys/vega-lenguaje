use super::{specialized_resource_layouts, ResourceSsaModule};
pub(super) fn validate_resource_metadata(
    resources: &ResourceSsaModule,
) -> std::result::Result<Vec<crate::resource_ir::ResourceTypeLayout>, String> {
    use crate::verified_ir::DestructorContract;
    let metadata = &resources.metadata;
    if let Some(declaration) = metadata.declarations.iter().find(|declaration| {
        declaration.kind == crate::resource_ir::ResourceDeclarationKind::Extern
            && declaration.abi == Some(crate::verified_ir::FrontendAbi::Rust)
    }) {
        return Err(format!(
            "ABI Rust para el módulo `{}` no puede emitirse como C; usa --build para compilar llamadas Rust nativas mediante Cargo",
            declaration.name
        ));
    }
    let concrete_layouts = match specialized_resource_layouts(metadata, &resources.functions) {
        Ok(layouts) => layouts,
        Err(error) => return Err(error.message),
    };
    if let Some(declaration) = metadata.declarations.iter().find(|declaration| {
        let supported_nominal = matches!(
            declaration.kind,
            crate::resource_ir::ResourceDeclarationKind::Struct
                | crate::resource_ir::ResourceDeclarationKind::Enum
        ) && concrete_layouts.iter().any(|layout| {
            (layout.name == declaration.name
                || layout.name.starts_with(&format!("{}_", declaration.name)))
                && matches!(
                    layout.kind,
                    crate::resource_ir::ResourceTypeLayoutKind::Struct { .. }
                        | crate::resource_ir::ResourceTypeLayoutKind::Enum { .. }
                )
        });
        !matches!(
            declaration.kind,
            crate::resource_ir::ResourceDeclarationKind::Import
                | crate::resource_ir::ResourceDeclarationKind::Extern
                | crate::resource_ir::ResourceDeclarationKind::Trait
                | crate::resource_ir::ResourceDeclarationKind::Impl
        ) && !supported_nominal
    }) {
        return Err(format!(
            "declaración {:?} '{}' sin lowering C Resource SSA",
            declaration.kind, declaration.name
        ));
    }
    if let Some(layout) = concrete_layouts.iter().find(|layout| {
        matches!(
            &layout.kind,
            crate::resource_ir::ResourceTypeLayoutKind::Opaque {
                destructor: DestructorContract::RustNative { .. }
            }
        )
    }) {
        return Err(format!(
            "layout '{}' requiere especialización o destructor no ejecutable desde C",
            layout.name
        ));
    }
    Ok(concrete_layouts)
}
