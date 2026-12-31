use super::statements::Stmt;

/// ABI seleccionado por un bloque externo. La forma antigua `extern modulo:`
/// conserva compatibilidad y equivale a `extern "C" modulo:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternAbi {
    C,
    Rust,
}

/// Declaraciones que describen de forma verificable una API externa.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExternDecl {
    pub(crate) abi: ExternAbi,
    pub(crate) module: String,
    pub(crate) types: Vec<ExternType>,
    pub(crate) functions: Vec<FnDecl>,
}

/// Tipo externo opaco, opcionalmente con campos conocidos por el frontend.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExternType {
    pub(crate) name: String,
    pub(crate) fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Attr {
    pub(crate) name: String,
    pub(crate) args: Vec<String>,
}

/// Nombre de tipo con argumentos genéricos: `List[T]`, `db.Conn`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeRef {
    pub(crate) name: String,
    pub(crate) args: Vec<TypeRef>,
}

impl TypeRef {
    /// Stable source-level identity used to distinguish concrete trait impls.
    pub(crate) fn identity_key(&self) -> String {
        if self.args.is_empty() {
            self.name.clone()
        } else {
            format!(
                "{}[{}]",
                self.name,
                self.args
                    .iter()
                    .map(Self::identity_key)
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GenericParam {
    pub(crate) name: String,
    pub(crate) bounds: Vec<TypeRef>,
}

/// Modo de paso de un parámetro: lectura (por defecto), `mut` o `own`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Read,
    Mut,
    Own,
}

/// Parámetro de función. En métodos propios `self` no tiene tipo;
/// en contratos externos, `self` lleva el tipo receptor explícito.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Param {
    pub(crate) name: String,
    pub(crate) mode: Mode,
    pub(crate) ty: Option<TypeRef>,
}

/// Función. En un trait, `body == None` si es solo una firma.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FnDecl {
    pub(crate) attrs: Vec<Attr>,
    pub(crate) is_async: bool,
    pub(crate) name: String,
    pub(crate) generics: Vec<GenericParam>,
    pub(crate) params: Vec<Param>,
    pub(crate) ret: Option<TypeRef>,
    /// Parámetro del que depende la vista devuelta (`-> str from s`).
    pub(crate) from: Option<String>,
    pub(crate) body: Option<Vec<Stmt>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) ty: TypeRef,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StructDecl {
    pub(crate) attrs: Vec<Attr>,
    pub(crate) name: String,
    pub(crate) generics: Vec<GenericParam>,
    pub(crate) fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VariantField {
    pub(crate) name: Option<String>,
    pub(crate) ty: TypeRef,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Variant {
    pub(crate) attrs: Vec<Attr>,
    pub(crate) name: String,
    pub(crate) fields: Vec<VariantField>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EnumDecl {
    pub(crate) attrs: Vec<Attr>,
    pub(crate) name: String,
    pub(crate) generics: Vec<GenericParam>,
    pub(crate) variants: Vec<Variant>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TraitDecl {
    pub(crate) name: String,
    pub(crate) generics: Vec<GenericParam>,
    pub(crate) fns: Vec<FnDecl>,
}

/// `impl Tipo:` o `impl Trait for Tipo:`. Si `for_type` es `Some`,
/// `target` es el trait y `for_type` el tipo que lo implementa.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ImplDecl {
    pub(crate) target: TypeRef,
    pub(crate) for_type: Option<TypeRef>,
    pub(crate) fns: Vec<FnDecl>,
}

impl ImplDecl {
    pub(crate) fn method_identity(&self, method: &FnDecl) -> String {
        let owner = self.for_type.as_ref().unwrap_or(&self.target);
        if self.for_type.is_some() && self.target.name == "From" && method.name == "from" {
            let source = self
                .target
                .args
                .first()
                .map(TypeRef::identity_key)
                .unwrap_or_else(|| "<missing-source>".into());
            format!("{}.from.{}", owner.name, source)
        } else {
            format!("{}.{}", owner.name, method.name)
        }
    }
}
