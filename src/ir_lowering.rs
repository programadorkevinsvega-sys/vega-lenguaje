//! Lowering from the checked Vega AST and its existing semantic facts into
//! the independent frontend representation in verified_ir::FrontendModule.

use std::collections::{HashMap, HashSet};

use crate::ast::{Expr, FnDecl, Item, Literal, Program, TypeRef};
use crate::checker::{OwnershipAccess, OwnershipFacts};
use crate::typeck::TypeFacts;
use crate::verified_ir;
use crate::verified_ir::{
    FrontendAccess, FrontendExpression, FrontendFunction, FrontendLocal, FrontendModule,
    FrontendParameter, FrontendPattern, LocalId, ParamMode, ValueId,
};

mod access_facts;
mod borrow_contracts;
mod declarations;
mod expression_helpers;
mod expression_origins;
mod expressions;
mod external_metadata;
mod function_lowering;
mod function_prepare;
mod locals;
mod module_lowering;
mod preservation;
mod statements;
mod type_facts;
mod type_layouts;
mod type_support;

#[cfg(test)]
pub(crate) use module_lowering::lower;
pub(crate) use type_support::{derives_copy, frontend_access, is_upper};

/// Produced only by the source lowering path after its source/IR checks pass.
/// Its fields are private so production backend construction cannot accept an
/// arbitrary frontend module.
pub(crate) struct LoweredFrontendModule {
    frontend: crate::verified_ir::FrontendModule,
}

impl LoweredFrontendModule {
    pub(crate) fn into_frontend(self) -> crate::verified_ir::FrontendModule {
        self.frontend
    }
}

pub(crate) fn lower_for_backend(
    program: &crate::ast::Program,
    type_facts: &crate::typeck::TypeFacts,
    ownership_facts: &crate::checker::OwnershipFacts,
) -> Result<LoweredFrontendModule, Vec<crate::verified_ir::Diagnostic>> {
    let frontend = module_lowering::lower(program, type_facts, ownership_facts)?;
    Ok(LoweredFrontendModule { frontend })
}

struct FunctionLowerer<'a> {
    source: &'a FnDecl,
    label: String,
    owner_type: Option<&'a TypeRef>,
    type_facts: &'a TypeFacts,
    ownership_facts: &'a OwnershipFacts,
    copy_types: &'a HashSet<String>,
    module_names: HashSet<String>,
    copy_generics: HashSet<String>,
    scopes: Vec<HashMap<String, LocalId>>,
    locals: Vec<FrontendLocal>,
    params: Vec<FrontendParameter>,
    expressions: Vec<FrontendExpression>,
    temporary_values: Vec<(ValueId, LocalId)>,
    /// Clone -> nodo equivalente del AST original, para consultar los hechos
    /// efímeros de typeck/ownership sin perder su identidad.
    expression_origins: HashMap<usize, usize>,
    loop_depth: usize,
    errors: Vec<verified_ir::Diagnostic>,
}

#[cfg(test)]
#[path = "ir_lowering/tests.rs"]
mod tests;
