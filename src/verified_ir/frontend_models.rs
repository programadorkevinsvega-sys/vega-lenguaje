#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrontendAccess {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum FrontendDeclarationKind {
    Import,
    Struct,
    Enum,
    Trait,
    Impl,
    Extern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrontendAbi {
    C,
    Rust,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendDeclaration {
    pub(crate) kind: FrontendDeclarationKind,
    pub(crate) name: String,
    pub(crate) abi: Option<FrontendAbi>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrontendModule {
    pub(crate) functions: Vec<FrontendFunction>,
    /// Declaraciones de módulo que deben conservarse aunque un backend todavía
    /// no tenga representación para ellas. Evita que el lowering las descarte
    /// silenciosamente antes de que el backend pueda rechazarlas.
    pub(crate) declarations: Vec<FrontendDeclaration>,
    /// Layouts fuente tipados que se verifican independientemente del AST.
    pub(crate) layouts: Vec<FrontendTypeLayout>,
    /// Contratos explícitos de procedencia para funciones externas sin cuerpo Vega.
    pub(crate) borrow_contracts: Vec<FrontendBorrowContract>,
    /// Nombres exactos de funciones y métodos externos declarados en bloques ABI.
    /// El verificador de ownership solo acepta transferencias a estos destinos
    /// después de que el type checker haya validado sus firmas.
    pub(crate) external_calls: Vec<String>,
    /// Firmas genéricas externas verificadas, conservadas para resolver la
    /// monomorfización C desde los tipos concretos de cada llamada.
    pub(crate) external_generics: Vec<FrontendExternalGeneric>,
    /// Concrete non-generic From implementations selected by semantic analysis.
    pub(crate) from_conversions: Vec<FrontendFromConversion>,
    /// Concrete generic specializations selected from checked frontend calls.
    pub(crate) specializations: Vec<FrontendSpecialization>,
    /// Identidad concreta y fingerprints de layout/Drop para cada función genérica
    /// especializada que forma parte de este módulo.
    pub(crate) monomorphized_instances: Vec<crate::runtime_semantics::MonomorphizedInstance>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendSpecialization {
    pub(crate) function: String,
    pub(crate) type_args: Vec<Type>,
}

/// A From implementation already selected and signature-checked by typeck.
/// Backend lowering may invoke this exact function but must not search trait
/// implementations or infer a conversion from type names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendFromConversion {
    pub(crate) source: Type,
    pub(crate) destination: Type,
    pub(crate) function: String,
    pub(crate) parameter_mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendExternalGeneric {
    pub(crate) name: String,
    pub(crate) generic_params: Vec<String>,
    pub(crate) parameter_types: Vec<Type>,
    pub(crate) return_type: Type,
}

/// Tipo almacenado en un campo de un layout. Los parámetros genéricos se
/// conservan simbólicamente hasta especializar una instancia concreta.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum LayoutType {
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
pub(crate) struct LayoutGenericParameter {
    pub(crate) name: String,
    pub(crate) bounds: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayoutField {
    pub(crate) name: String,
    pub(crate) ty: LayoutType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayoutVariant {
    pub(crate) name: String,
    pub(crate) fields: Vec<LayoutField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DestructorContract {
    /// La biblioteca C debe exportar exactamente este símbolo y aceptar el
    /// handle opaco que se entrega al destruirlo.
    C { symbol: String },
    /// La destrucción corresponde al tipo Rust real. No se traduce a C ABI.
    RustNative { type_path: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FrontendTypeLayoutKind {
    Struct { fields: Vec<LayoutField> },
    Enum { variants: Vec<LayoutVariant> },
    Opaque { destructor: DestructorContract },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendTypeLayout {
    pub(crate) name: String,
    pub(crate) generic_params: Vec<LayoutGenericParameter>,
    pub(crate) derives_copy: bool,
    pub(crate) kind: FrontendTypeLayoutKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendBorrowContract {
    pub(crate) callee: String,
    pub(crate) params: Vec<String>,
    pub(crate) return_origin: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendParameter {
    pub(crate) local: LocalId,
    pub(crate) mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendLocal {
    pub(crate) id: LocalId,
    pub(crate) name: String,
    pub(crate) ty: Type,
    pub(crate) mutable: bool,
    pub(crate) parameter: Option<ParamMode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendFunction {
    pub(crate) name: String,
    pub(crate) params: Vec<FrontendParameter>,
    pub(crate) generic_params: Vec<String>,
    pub(crate) generic_bounds: Vec<(String, Vec<String>)>,
    pub(crate) attributes: Vec<(String, Vec<String>)>,
    pub(crate) is_async: bool,
    pub(crate) return_type: Type,
    pub(crate) return_origin: Option<String>,
    pub(crate) locals: Vec<FrontendLocal>,
    pub(crate) expressions: Vec<FrontendExpression>,
    /// Valores propietarios temporales materializados en slots locales ocultos.
    pub(crate) temporary_values: Vec<(ValueId, LocalId)>,
    pub(crate) body: Vec<FrontendStatement>,
    /// CFG de control y ownership generado desde el frontend estructurado.
    pub(crate) ownership_cfg: crate::frontend_model::ownership_cfg::OwnershipCfg,
    /// True only when the ownership checker returned a checked-function fact
    /// for this exact function/method label.
    pub(crate) ownership_checked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendExpression {
    pub(crate) id: ValueId,
    pub(crate) ty: Type,
    pub(crate) access: FrontendAccess,
    pub(crate) kind: FrontendExpressionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrontendBinaryOp {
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
pub(crate) enum FrontendExpressionKind {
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
    #[cfg(test)]
    pub(crate) fn string_utf8_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::String(value) => Some(value.as_bytes()),
            _ => None,
        }
    }

    /// Returns the physical byte length of a String literal, suitable for
    /// constructing the runtime's pointer/length representation.
    #[cfg(test)]
    pub(crate) fn string_byte_len(&self) -> Option<usize> {
        self.string_utf8_bytes().map(<[u8]>::len)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FrontendCallable {
    Named(String),
    Value(ValueId),
    Method { receiver: ValueId, name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrontendStatement {
    pub(crate) kind: FrontendStatementKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FrontendStatementKind {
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
pub(crate) enum FrontendPattern {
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
use crate::frontend_model::{LocalId, ParamMode, Type, UnaryOp, ValueId};
