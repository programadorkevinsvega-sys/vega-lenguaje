use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::{Expr, Mode, TypeRef};
use crate::contracts::ContractRegistry;
use crate::typeck::TypeFacts;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CheckError {
    pub(crate) func: String,
    pub(crate) line: usize,
    pub(crate) msg: String,
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "error de ownership en `{}` (línea {}): {}",
                self.func, self.line, self.msg
            )
        } else {
            write!(f, "error de ownership en `{}`: {}", self.func, self.msg)
        }
    }
}

impl std::error::Error for CheckError {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::checker) enum Ty {
    Copy,
    Owned,
    View,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::checker) enum State {
    Live,
    Moved,
    MaybeMoved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::checker) struct Var {
    pub(super) mutable: bool,
    pub(super) ty: Ty,
    pub(super) borrowed: bool,
    pub(super) state: State,
}

#[derive(Clone, Default, PartialEq)]
pub(in crate::checker) struct Env {
    pub(super) vars: HashMap<String, Var>,
    pub(super) loans: Vec<Loan>,
    pub(super) callables: HashMap<String, FnSig>,
    pub(super) places: HashMap<PlacePath, State>,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::checker) struct FnSig {
    pub(super) params: Vec<Mode>,
    pub(super) self_mode: Option<Mode>,
    pub(super) ret: Ty,
    pub(super) ret_head: Option<String>,
    pub(super) from: Option<usize>,
    pub(super) from_self: bool,
}

pub(in crate::checker) enum Callee {
    Func(FnSig),
    Method(FnSig),
    Ctor(String),
    Unknown,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::checker) enum Ctx {
    Read,
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::checker) enum Access {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwnershipAccess {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct OwnershipFacts {
    pub(crate) expression_accesses: HashMap<usize, OwnershipAccess>,
    pub(crate) checked_functions: HashSet<String>,
}

pub(in crate::checker) struct ArgUse<'a> {
    pub(super) expr: &'a Expr,
    pub(super) access: Access,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::checker) enum Projection {
    Field(String),
    IndexUnknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::checker) struct PlacePath {
    pub(super) root: String,
    pub(super) projections: Vec<Projection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::checker) enum LoanKind {
    Shared,
    Mutable,
    Owned,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::checker) struct Loan {
    pub(super) place: PlacePath,
    pub(super) kind: LoanKind,
    pub(super) holder: Option<String>,
}

pub(in crate::checker) struct Checker {
    pub(super) fns: HashMap<String, FnSig>,
    pub(super) external_fns: HashMap<(String, String), FnSig>,
    pub(super) methods_by_type: HashMap<(String, String), FnSig>,
    pub(super) trait_methods: HashMap<(String, String), FnSig>,
    pub(super) generic_traits: HashMap<(String, String), Vec<String>>,
    pub(super) copy_types: HashSet<String>,
    pub(super) field_types: HashMap<(String, String), TypeRef>,
    pub(super) errors: Vec<CheckError>,
    pub(super) cur_fn: String,
    pub(super) cur_line: usize,
    pub(super) frozen: Vec<String>,
    pub(super) live_after: HashMap<usize, HashSet<String>>,
    pub(super) cur_return_from: Option<String>,
    pub(super) cur_return_view: bool,
    pub(super) facts: TypeFacts,
    pub(super) contracts: ContractRegistry,
    pub(super) ownership_facts: OwnershipFacts,
}
