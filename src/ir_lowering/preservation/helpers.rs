use crate::ast::Expr;
use crate::verified_ir::{FrontendFunction, LocalId, Type};

use super::super::FunctionLowerer;

pub(super) struct Binding<'a> {
    pub(super) local: LocalId,
    pub(super) name: &'a str,
    pub(super) mutable: bool,
    pub(super) annotation: Option<&'a crate::ast::TypeRef>,
    pub(super) value: &'a Expr,
}

pub(super) fn verify_binding(
    lowerer: &FunctionLowerer<'_>,
    function: &FrontendFunction,
    binding: Binding<'_>,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    let expected_type = binding
        .annotation
        .map(|ty| lowerer.type_ref(ty))
        .or_else(|| lowerer.source_expression_type(binding.value))
        .unwrap_or_else(|| Type::Unknown(format!("binding {}", binding.name)));
    let expected_type = lowerer.binding_type(binding.name, expected_type);
    match function.locals.get(binding.local.0 as usize) {
        Some(actual)
            if actual.id == binding.local
                && actual.name == binding.name
                && actual.mutable == binding.mutable
                && actual.parameter.is_none()
                && actual.ty == expected_type => {}
        _ => diagnostics.push(lowerer.source_diagnostic(format!(
            "binding fuente '{}' no conserva tipo, identidad o mutabilidad",
            binding.name
        ))),
    }
}

pub(super) fn verify_local_name(
    lowerer: &FunctionLowerer<'_>,
    function: &FrontendFunction,
    local: LocalId,
    name: &str,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    if !function
        .locals
        .get(local.0 as usize)
        .is_some_and(|actual| actual.name == name)
    {
        diagnostics.push(lowerer.source_diagnostic(format!(
            "asignación fuente a '{name}' dirigida a otro local"
        )));
    }
}
