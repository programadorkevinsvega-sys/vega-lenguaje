use super::expressions::{Expr, Literal};

/// Sentencia con la línea (1-based) donde empieza.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stmt {
    pub(crate) kind: StmtKind,
    pub(crate) line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StmtKind {
    /// `var x = ...` o `x: Tipo = ...`.
    Let {
        name: String,
        mutable: bool,
        ty: Option<super::declarations::TypeRef>,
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
pub(crate) struct Arm {
    pub(crate) pattern: Pattern,
    pub(crate) body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pattern {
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
