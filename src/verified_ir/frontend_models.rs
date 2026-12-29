#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendAccess {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FrontendDeclarationKind {
    Import,
    Struct,
    Enum,
    Trait,
    Impl,
    Extern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendAbi {
    C,
    Rust,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendDeclaration {
    pub kind: FrontendDeclarationKind,
    pub name: String,
    pub abi: Option<FrontendAbi>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontendModule {
    pub functions: Vec<FrontendFunction>,
    /// Declaraciones de módulo que deben conservarse aunque un backend todavía
    /// no tenga representación para ellas. Evita que el lowering las descarte
    /// silenciosamente antes de que el backend pueda rechazarlas.
    pub declarations: Vec<FrontendDeclaration>,
    /// Layouts fuente tipados que se verifican independientemente del AST.
    pub layouts: Vec<FrontendTypeLayout>,
    /// Contratos explícitos de procedencia para funciones externas sin cuerpo Vega.
    pub borrow_contracts: Vec<FrontendBorrowContract>,
    /// Nombres exactos de funciones y métodos externos declarados en bloques ABI.
    /// El verificador de ownership solo acepta transferencias a estos destinos
    /// después de que el type checker haya validado sus firmas.
    pub external_calls: Vec<String>,
    /// Firmas genéricas externas verificadas, conservadas para resolver la
    /// monomorfización C desde los tipos concretos de cada llamada.
    pub external_generics: Vec<FrontendExternalGeneric>,
    /// Concrete non-generic From implementations selected by semantic analysis.
    pub from_conversions: Vec<FrontendFromConversion>,
    /// Identidad concreta y fingerprints de layout/Drop para cada función genérica
    /// especializada que forma parte de este módulo.
    pub monomorphized_instances: Vec<crate::runtime_semantics::MonomorphizedInstance>,
}

/// A From implementation already selected and signature-checked by typeck.
/// Backend lowering may invoke this exact function but must not search trait
/// implementations or infer a conversion from type names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendFromConversion {
    pub source: Type,
    pub destination: Type,
    pub function: String,
    pub parameter_mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendExternalGeneric {
    pub name: String,
    pub generic_params: Vec<String>,
    pub parameter_types: Vec<Type>,
    pub return_type: Type,
}

/// Tipo almacenado en un campo de un layout. Los parámetros genéricos se
/// conservan simbólicamente hasta especializar una instancia concreta.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayoutType {
    Unit,
    Bool,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    Char,
    String,
    Parameter(String),
    Named {
        name: String,
        args: Vec<LayoutType>,
    },
    /// Las vistas y referencias no poseen el valor apuntado. No se permiten
    /// como campos propietarios en layouts verificables v0.
    View,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutGenericParameter {
    pub name: String,
    pub bounds: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutField {
    pub name: String,
    pub ty: LayoutType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutVariant {
    pub name: String,
    pub fields: Vec<LayoutField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DestructorContract {
    /// La biblioteca C debe exportar exactamente este símbolo y aceptar el
    /// handle opaco que se entrega al destruirlo.
    C { symbol: String },
    /// La destrucción corresponde al tipo Rust real. No se traduce a C ABI.
    RustNative { type_path: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendTypeLayoutKind {
    Struct { fields: Vec<LayoutField> },
    Enum { variants: Vec<LayoutVariant> },
    Opaque { destructor: DestructorContract },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendTypeLayout {
    pub name: String,
    pub generic_params: Vec<LayoutGenericParameter>,
    pub derives_copy: bool,
    pub kind: FrontendTypeLayoutKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendBorrowContract {
    pub callee: String,
    pub params: Vec<String>,
    pub return_origin: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendParameter {
    pub local: LocalId,
    pub mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendLocal {
    pub id: LocalId,
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
    pub parameter: Option<ParamMode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendFunction {
    pub name: String,
    pub params: Vec<FrontendParameter>,
    pub generic_params: Vec<String>,
    pub generic_bounds: Vec<(String, Vec<String>)>,
    pub attributes: Vec<(String, Vec<String>)>,
    pub is_async: bool,
    pub return_type: Type,
    pub return_origin: Option<String>,
    pub locals: Vec<FrontendLocal>,
    pub expressions: Vec<FrontendExpression>,
    /// Valores propietarios temporales materializados en slots locales ocultos.
    pub temporary_values: Vec<(ValueId, LocalId)>,
    pub body: Vec<FrontendStatement>,
    /// CFG de control y ownership generado desde el frontend estructurado.
    pub ownership_cfg: crate::ownership_cfg::OwnershipCfg,
    /// True only when the ownership checker returned a checked-function fact
    /// for this exact function/method label.
    pub ownership_checked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendExpression {
    pub id: ValueId,
    pub ty: Type,
    pub access: FrontendAccess,
    pub kind: FrontendExpressionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendBinaryOp {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendExpressionKind {
    Bool(bool),
    I64(i64),
    F64Bits(u64),
    String(String),
    Local(LocalId),
    Symbol(String),
    Unary {
        op: UnaryOp,
        operand: ValueId,
    },
    Binary {
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
    },
    Call {
        callee: FrontendCallable,
        arguments: Vec<ValueId>,
        argument_modes: Vec<ParamMode>,
        expected_argument_types: Vec<Type>,
        receiver_mode: Option<ParamMode>,
    },
    Field {
        base: ValueId,
        name: String,
    },
    Index {
        base: ValueId,
        index: ValueId,
    },
    Try(ValueId),
    Await(ValueId),
    Lambda {
        parameters: Vec<String>,
        body: ValueId,
    },
    List(Vec<ValueId>),
    Map(Vec<(ValueId, ValueId)>),
}

impl FrontendExpressionKind {
    /// Returns the exact UTF-8 payload of a String literal in the verified
    /// frontend IR. The returned slice is the original byte sequence; its
    /// length is a byte count (not a Unicode scalar or grapheme count).
    pub fn string_utf8_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::String(value) => Some(value.as_bytes()),
            _ => None,
        }
    }

    /// Returns the physical byte length of a String literal, suitable for
    /// constructing the runtime's pointer/length representation.
    pub fn string_byte_len(&self) -> Option<usize> {
        self.string_utf8_bytes().map(<[u8]>::len)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendCallable {
    Named(String),
    Value(ValueId),
    Method { receiver: ValueId, name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendStatement {
    pub kind: FrontendStatementKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendStatementKind {
    Declare {
        local: LocalId,
        value: ValueId,
    },
    AssignLocal {
        local: LocalId,
        value: ValueId,
    },
    AssignPlace {
        target: ValueId,
        value: ValueId,
    },
    Return(Option<ValueId>),
    If {
        branches: Vec<(ValueId, Vec<FrontendStatement>)>,
        else_body: Option<Vec<FrontendStatement>>,
    },
    While {
        condition: ValueId,
        body: Vec<FrontendStatement>,
    },
    For {
        pattern: FrontendPattern,
        mutable: bool,
        iterable: ValueId,
        body: Vec<FrontendStatement>,
    },
    Match {
        scrutinee: ValueId,
        arms: Vec<(FrontendPattern, Vec<FrontendStatement>)>,
    },
    Break,
    Continue,
    Evaluate(ValueId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendPattern {
    Wildcard,
    Bool(bool),
    I64(i64),
    F64Bits(u64),
    String(String),
    Bind(LocalId),
    Variant {
        name: String,
        args: Vec<FrontendPattern>,
    },
}
