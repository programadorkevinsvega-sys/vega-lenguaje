//! AST del lenguaje (v0). Todavía sin posiciones (línea/columna) en los nodos;
//! se agregarán cuando el verificador necesite reportar errores precisos.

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

/// ABI seleccionado por un bloque externo. La forma antigua `extern modulo:`
/// conserva compatibilidad y equivale a `extern "C" modulo:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternAbi {
    C,
    Rust,
}

/// Declaraciones que describen de forma verificable una API externa.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternDecl {
    pub abi: ExternAbi,
    pub module: String,
    pub types: Vec<ExternType>,
    pub functions: Vec<FnDecl>,
}

/// Tipo externo opaco, opcionalmente con campos conocidos por el frontend.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternType {
    pub name: String,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attr {
    pub name: String,
    pub args: Vec<String>,
}

/// Nombre de tipo con argumentos genéricos: `List[T]`, `db.Conn`.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeRef {
    pub name: String,
    pub args: Vec<TypeRef>,
}

impl TypeRef {
    /// Stable source-level identity used to distinguish concrete trait impls.
    pub fn identity_key(&self) -> String {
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
pub struct GenericParam {
    pub name: String,
    pub bounds: Vec<TypeRef>,
}

/// Modo de paso de un parámetro: lectura (por defecto), `mut` o `own`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Read,
    Mut,
    Own,
}

/// Parámetro de función. En métodos propios `self` no tiene tipo;
/// en contratos externos, `self` lleva el tipo receptor explícito.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub mode: Mode,
    pub ty: Option<TypeRef>,
}

/// Función. En un trait, `body == None` si es solo una firma.
#[derive(Debug, Clone, PartialEq)]
pub struct FnDecl {
    pub attrs: Vec<Attr>,
    pub is_async: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub ret: Option<TypeRef>,
    /// Parámetro del que depende la vista devuelta (`-> str from s`).
    pub from: Option<String>,
    pub body: Option<Vec<Stmt>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: TypeRef,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructDecl {
    pub attrs: Vec<Attr>,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantField {
    pub name: Option<String>,
    pub ty: TypeRef,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub attrs: Vec<Attr>,
    pub name: String,
    pub fields: Vec<VariantField>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumDecl {
    pub attrs: Vec<Attr>,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub variants: Vec<Variant>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraitDecl {
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub fns: Vec<FnDecl>,
}

/// `impl Tipo:` o `impl Trait for Tipo:`. Si `for_type` es `Some`,
/// `target` es el trait y `for_type` el tipo que lo implementa.
#[derive(Debug, Clone, PartialEq)]
pub struct ImplDecl {
    pub target: TypeRef,
    pub for_type: Option<TypeRef>,
    pub fns: Vec<FnDecl>,
}

impl ImplDecl {
    pub fn method_identity(&self, method: &FnDecl) -> String {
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

/// Sentencia con la línea (1-based) donde empieza.
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// `var x = ...` o `x: Tipo = ...`.
    Let {
        name: String,
        mutable: bool,
        ty: Option<TypeRef>,
        value: Expr,
    },
    /// `lugar = expr`. Cuando el lugar es un nombre simple sin `var` ni tipo,
    /// el verificador decide si es una declaración nueva (inmutable) o una
    /// reasignación (válida solo si la variable fue declarada con `var`).
    Assign {
        target: Expr,
        value: Expr,
    },
    Return(Option<Expr>),
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Option<Vec<Stmt>>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    For {
        pattern: Pattern,
        mutable: bool,
        iter: Expr,
        body: Vec<Stmt>,
    },
    Match {
        scrutinee: Expr,
        arms: Vec<Arm>,
    },
    Break,
    Continue,
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    pub pattern: Pattern,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Wildcard,
    Lit(Literal),
    /// Nombre suelto: variable nueva o variante sin datos; lo decide el
    /// verificador de tipos.
    Bind(String),
    Variant {
        name: String,
        args: Vec<Pattern>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

/// Argumento de una llamada; `mutable` si se escribió `mut x`.
#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    pub mutable: bool,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Literal),
    Name(String),
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Arg>,
    },
    Field {
        obj: Box<Expr>,
        name: String,
    },
    Index {
        obj: Box<Expr>,
        index: Box<Expr>,
    },
    Try(Box<Expr>),
    Await(Box<Expr>),
    Lambda {
        params: Vec<String>,
        body: Box<Expr>,
    },
    List(Vec<Expr>),
    Map(Vec<(Expr, Expr)>),
}
