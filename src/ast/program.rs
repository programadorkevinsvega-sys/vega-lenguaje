use super::declarations::{EnumDecl, ExternDecl, FnDecl, ImplDecl, StructDecl, TraitDecl};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Program {
    pub(crate) items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Import(Vec<String>),
    Fn(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Impl(ImplDecl),
    /// Contratos verificados para un módulo FFI/importado.
    Extern(ExternDecl),
}
