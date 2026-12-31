use crate::ast::{Item, Program};
use crate::verified_ir;

pub(super) fn collect_declarations(program: &Program) -> Vec<verified_ir::FrontendDeclaration> {
    program
        .items
        .iter()
        .filter_map(|item| {
            use verified_ir::{FrontendAbi, FrontendDeclaration, FrontendDeclarationKind as Kind};
            let (kind, name, abi) = match item {
                Item::Fn(_) => return None,
                Item::Import(path) => (Kind::Import, path.join("."), None),
                Item::Struct(declaration) => (Kind::Struct, declaration.name.clone(), None),
                Item::Enum(declaration) => (Kind::Enum, declaration.name.clone(), None),
                Item::Trait(declaration) => (Kind::Trait, declaration.name.clone(), None),
                Item::Impl(declaration) => (
                    Kind::Impl,
                    if let Some(for_type) = &declaration.for_type {
                        format!(
                            "{} for {}",
                            declaration.target.identity_key(),
                            for_type.identity_key()
                        )
                    } else {
                        declaration.target.identity_key()
                    },
                    None,
                ),
                Item::Extern(declaration) => (
                    Kind::Extern,
                    declaration.module.clone(),
                    Some(match declaration.abi {
                        crate::ast::ExternAbi::C => FrontendAbi::C,
                        crate::ast::ExternAbi::Rust => FrontendAbi::Rust,
                    }),
                ),
            };
            Some(FrontendDeclaration { kind, name, abi })
        })
        .collect()
}
