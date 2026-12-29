//! AST del lenguaje (v0). Todavía sin posiciones (línea/columna) en los nodos;
//! se agregarán cuando el verificador necesite reportar errores precisos.

mod declarations;
mod expressions;
mod program;
mod statements;

pub use declarations::{
    Attr, EnumDecl, ExternAbi, ExternDecl, ExternType, Field, FnDecl, GenericParam, ImplDecl, Mode,
    Param, StructDecl, TraitDecl, TypeRef, Variant, VariantField,
};
pub use expressions::{Arg, BinOp, Expr, Literal, UnOp};
pub use program::{Item, Program};
pub use statements::{Arm, Pattern, Stmt, StmtKind};
