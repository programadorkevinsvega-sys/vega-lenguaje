use super::{Item, Program};
pub(super) fn collect_module_names(program: &Program) -> HashSet<String> {
    let mut modules = HashSet::new();
    for item in &program.items {
        match item {
            Item::Import(path) => {
                if let Some(module) = path.first() {
                    modules.insert(module.clone());
                }
            }
            Item::Extern(external) => {
                modules.insert(external.module.clone());
            }
            _ => {}
        }
    }
    modules
}

pub(super) fn collect_copy_types(program: &Program) -> HashSet<String> {
    let mut names: HashSet<String> = [
        "Unit", "Bool", "Int", "Int8", "Int16", "Int32", "Int64", "UInt", "UInt8", "UInt16",
        "UInt32", "UInt64", "Float", "Float32", "Float64", "Char",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    for item in &program.items {
        match item {
            Item::Struct(declaration) if derives_copy(&declaration.attrs) => {
                names.insert(declaration.name.clone());
            }
            Item::Enum(declaration) if derives_copy(&declaration.attrs) => {
                names.insert(declaration.name.clone());
            }
            _ => {}
        }
    }
    names
}

pub(crate) fn derives_copy(attrs: &[ast::Attr]) -> bool {
    attrs.iter().any(|attribute| {
        attribute.name == "derive" && attribute.args.iter().any(|trait_name| trait_name == "Copy")
    })
}

pub(super) fn param_mode(mode: Mode) -> ParamMode {
    match mode {
        Mode::Read => ParamMode::Read,
        Mode::Mut => ParamMode::Mut,
        Mode::Own => ParamMode::Own,
    }
}

pub(super) fn param_mode_from_access(access: OwnershipAccess) -> ParamMode {
    match access {
        OwnershipAccess::Read => ParamMode::Read,
        OwnershipAccess::Mut => ParamMode::Mut,
        OwnershipAccess::Own => ParamMode::Own,
    }
}

pub(crate) fn frontend_access(access: OwnershipAccess) -> FrontendAccess {
    match access {
        OwnershipAccess::Read => FrontendAccess::Read,
        OwnershipAccess::Mut => FrontendAccess::Mut,
        OwnershipAccess::Own => FrontendAccess::Own,
    }
}

pub(crate) fn is_upper(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}
use std::collections::HashSet;

use crate::ast::{self, Mode};
use crate::checker::OwnershipAccess;
use crate::verified_ir::{FrontendAccess, ParamMode};
