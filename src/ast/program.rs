use super::declarations::{EnumDecl, ExternDecl, FnDecl, ImplDecl, StructDecl, TraitDecl};

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Import(Vec<String>),
    Fn(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Impl(ImplDecl),
    /// Contratos verificados para un módulo FFI/importado.
    Extern(ExternDecl),
}
