use crate::ast::Mode;
use crate::verified_ir;
use crate::verified_ir::{FrontendFunction, FrontendParameter, Type};

use super::expression_origins::register_statement_expr_pairs;
use super::type_support::param_mode;
use super::FunctionLowerer;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn lower(mut self) -> Result<FrontendFunction, Vec<verified_ir::Diagnostic>> {
        let source_body = self.source.body.clone().unwrap_or_default();
        if let Some(original_body) = self.source.body.as_deref() {
            register_statement_expr_pairs(
                original_body,
                &source_body,
                &mut self.expression_origins,
            );
        }
        let mut return_type = self
            .source
            .ret
            .as_ref()
            .map(|ty| self.type_ref(ty))
            .unwrap_or(Type::Unit);
        if let Some(kind) = self.type_facts.return_kinds.get(&self.label).copied() {
            return_type = Self::with_ownership_kind(return_type, kind);
        }
        let return_origin = self.source.from.clone();

        for parameter in &self.source.params {
            let ty = match &parameter.ty {
                Some(ty) => self.type_ref(ty),
                None if parameter.name == "self" => self
                    .owner_type
                    .map(|ty| self.type_ref(ty))
                    .unwrap_or_else(|| Type::Unknown("Self".into())),
                None => Type::Unknown(format!("parámetro {}", parameter.name)),
            };
            let ty = self.binding_type(&parameter.name, ty);
            let mode = param_mode(parameter.mode);
            let local = self.add_local(
                &parameter.name,
                ty,
                parameter.mode != Mode::Read,
                Some(mode),
            );
            self.params.push(FrontendParameter { local, mode });
        }

        let body = self.lower_statements_with_tail(&source_body, false, return_type != Type::Unit);
        if !self.errors.is_empty() {
            return Err(self.errors);
        }

        if !self.ownership_facts.checked_functions.contains(&self.label) {
            return Err(vec![self.diagnostic(
                "el frontend no entregó un hecho de verificación de ownership para esta función",
            )]);
        }

        Ok(FrontendFunction {
            name: self.label,
            params: self.params,
            generic_params: self
                .source
                .generics
                .iter()
                .map(|generic| generic.name.clone())
                .collect(),
            generic_bounds: self
                .source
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
                .collect(),
            attributes: self
                .source
                .attrs
                .iter()
                .map(|attribute| (attribute.name.clone(), attribute.args.clone()))
                .collect(),
            is_async: self.source.is_async,
            return_type,
            return_origin,
            locals: self.locals,
            expressions: self.expressions,
            temporary_values: self.temporary_values,
            body,
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        })
    }
}
