#[path = "preservation/expressions.rs"]
mod expressions;
#[path = "preservation/helpers.rs"]
mod helpers;
#[path = "preservation/patterns.rs"]
mod patterns;
#[path = "preservation/statements.rs"]
mod statements;

use crate::ast::{Mode, Stmt};
use crate::checker::OwnershipAccess;
use crate::verified_ir::{Diagnostic, FrontendFunction, ParamMode, Type};

use super::type_support::param_mode;
use super::FunctionLowerer;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn verify_source_function(
        &self,
        function: &FrontendFunction,
        source_body: &[Stmt],
        implicit_return: bool,
    ) -> Result<(), Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        self.verify_source_signature(function, &mut diagnostics);
        statements::verify_source_statements(
            self,
            function,
            source_body,
            &function.body,
            implicit_return,
            &mut diagnostics,
        );
        if diagnostics.is_empty() {
            Ok(())
        } else {
            Err(diagnostics)
        }
    }

    fn verify_source_signature(
        &self,
        function: &FrontendFunction,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let source = self.source;
        if function.name != self.label
            || function.generic_params
                != source
                    .generics
                    .iter()
                    .map(|generic| generic.name.clone())
                    .collect::<Vec<_>>()
            || function.generic_bounds
                != source
                    .generics
                    .iter()
                    .map(|generic| {
                        (
                            generic.name.clone(),
                            generic
                                .bounds
                                .iter()
                                .map(|bound| bound.name.clone())
                                .collect(),
                        )
                    })
                    .collect::<Vec<_>>()
            || function.attributes
                != source
                    .attrs
                    .iter()
                    .map(|attribute| (attribute.name.clone(), attribute.args.clone()))
                    .collect::<Vec<_>>()
            || function.is_async != source.is_async
            || function.return_origin != source.from
            || !self.ownership_facts.checked_functions.contains(&self.label)
            || !function.ownership_checked
        {
            diagnostics.push(self.diagnostic(
                "la identidad o metadata de firma no corresponde a la declaración fuente",
            ));
        }

        let mut expected_return = source
            .ret
            .as_ref()
            .map(|ty| self.type_ref(ty))
            .unwrap_or(Type::Unit);
        if let Some(kind) = self.type_facts.return_kinds.get(&self.label).copied() {
            expected_return = FunctionLowerer::with_ownership_kind(expected_return, kind);
        }
        if function.return_type != expected_return {
            diagnostics.push(self.diagnostic(format!(
                "tipo de retorno IR {:?} distinto del tipo fuente comprobado {:?}",
                function.return_type, expected_return
            )));
        }

        if function.params.len() != source.params.len() {
            diagnostics.push(self.diagnostic(format!(
                "aridad de firma IR {} distinta de la fuente {}",
                function.params.len(),
                source.params.len()
            )));
        }
        for (index, parameter) in source.params.iter().enumerate() {
            let Some(lowered) = function.params.get(index) else {
                continue;
            };
            let expected_type = match &parameter.ty {
                Some(ty) => self.type_ref(ty),
                None if parameter.name == "self" => self
                    .owner_type
                    .map(|ty| self.type_ref(ty))
                    .unwrap_or_else(|| Type::Unknown("Self".into())),
                None => Type::Unknown(format!("parámetro {}", parameter.name)),
            };
            let expected_type = self.binding_type(&parameter.name, expected_type);
            let expected_mode = param_mode(parameter.mode);
            match function.locals.get(lowered.local.0 as usize) {
                Some(local)
                    if local.name == parameter.name
                        && local.ty == expected_type
                        && local.mutable == (parameter.mode != Mode::Read)
                        && local.parameter == Some(expected_mode)
                        && lowered.mode == expected_mode => {}
                _ => diagnostics.push(self.diagnostic(format!(
                    "parámetro IR '{}' no conserva identidad, tipo o modo de la fuente",
                    parameter.name
                ))),
            }
        }
    }

    pub(super) fn expected_access(
        &self,
        expression: &crate::ast::Expr,
        override_access: Option<OwnershipAccess>,
    ) -> Result<crate::verified_ir::FrontendAccess, Diagnostic> {
        self.access_for(expression, override_access)
    }

    pub(super) fn expected_mode(
        &self,
        expression: &crate::ast::Expr,
    ) -> Result<ParamMode, Diagnostic> {
        self.mode_for_access(expression)
    }

    pub(super) fn verify_source_expression(
        &self,
        source: &crate::ast::Expr,
        value: crate::verified_ir::ValueId,
        function: &FrontendFunction,
        override_access: Option<OwnershipAccess>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        expressions::verify_source_expression(
            self,
            source,
            value,
            function,
            override_access,
            diagnostics,
        );
    }

    pub(super) fn source_expression_type(&self, source: &crate::ast::Expr) -> Option<Type> {
        self.expression_type(source)
    }

    pub(super) fn source_diagnostic(&self, message: impl Into<String>) -> Diagnostic {
        self.diagnostic(message)
    }
}
