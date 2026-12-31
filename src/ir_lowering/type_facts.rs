use super::FunctionLowerer;
use super::{frontend_access, Expr, FrontendAccess, OwnershipAccess, ParamMode};
use crate::ast::TypeRef;
use crate::typeck::{Type as CheckedType, VarKind};
use crate::verified_ir::{self, Type, ValueOwnership};

impl<'a> FunctionLowerer<'a> {
    pub(super) fn type_ref(&self, ty: &TypeRef) -> Type {
        if ty.name == "str" {
            return Type::Ref {
                kind: verified_ir::BorrowKind::Shared,
                pointee: Box::new(Type::String),
            };
        }
        if ty.name == "Slice" {
            let args = ty.args.iter().map(|arg| self.type_ref(arg)).collect();
            return Type::Vega {
                head: "Slice".into(),
                args,
                ownership: ValueOwnership::View,
            };
        }
        let args = ty
            .args
            .iter()
            .map(|arg| self.type_ref(arg))
            .collect::<Vec<_>>();
        self.named_type(&ty.name, args)
    }

    pub(super) fn checked_type(&self, ty: &CheckedType) -> Type {
        match ty {
            CheckedType::Con(name, args) => {
                let args = args
                    .iter()
                    .map(|arg| self.checked_type(arg))
                    .collect::<Vec<_>>();
                if name == "str" {
                    Type::Ref {
                        kind: verified_ir::BorrowKind::Shared,
                        pointee: Box::new(Type::String),
                    }
                } else if name == "Slice" {
                    Type::Vega {
                        head: name.clone(),
                        args,
                        ownership: ValueOwnership::View,
                    }
                } else {
                    self.named_type(name, args)
                }
            }
            CheckedType::Fn(params, result) => Type::Function {
                params: params
                    .iter()
                    .map(|param| self.checked_type(param))
                    .collect(),
                result: Box::new(self.checked_type(result)),
            },
            CheckedType::Never => Type::Unit,
            CheckedType::Var(index) => Type::Unknown(format!("tipo sin resolver {index}")),
            CheckedType::Dyn => Type::Unknown("dyn".into()),
        }
    }

    pub(super) fn named_type(&self, name: &str, args: Vec<Type>) -> Type {
        match name {
            "Unit" => Type::Unit,
            "Bool" => Type::Bool,
            "Int" | "Int64" => Type::I64,
            "Float" | "Float64" => Type::F64,
            "String" => Type::String,
            _ => {
                let ownership = if self.copy_types.contains(name)
                    || self.copy_generics.contains(name)
                    || ((name == "Option" || name == "Result") && args.iter().all(Type::is_copy))
                {
                    ValueOwnership::Copy
                } else {
                    ValueOwnership::Owned
                };
                Type::Vega {
                    head: name.to_string(),
                    args,
                    ownership,
                }
            }
        }
    }

    pub(super) fn expression_type(&self, expression: &Expr) -> Option<Type> {
        let key = self.fact_key(expression);
        self.type_facts.expression_types.get(&key).map(|ty| {
            let checked = self.checked_type(ty);
            match self.type_facts.expression_kinds.get(&key).copied() {
                Some(kind) => Self::with_ownership_kind(checked, kind),
                None => checked,
            }
        })
    }

    pub(super) fn binding_type(&self, name: &str, fallback: Type) -> Type {
        let key = (self.label.clone(), name.to_string());
        let ty = self
            .type_facts
            .variable_types
            .get(&key)
            .map(|ty| self.checked_type(ty))
            .unwrap_or(fallback);
        match self.type_facts.kinds.get(&key).copied() {
            Some(kind) => Self::with_ownership_kind(ty, kind),
            None => ty,
        }
    }

    pub(super) fn with_ownership_kind(ty: Type, kind: VarKind) -> Type {
        match ty {
            Type::Vega { head, args, .. } => Type::Vega {
                head,
                args,
                ownership: match kind {
                    VarKind::Copy => ValueOwnership::Copy,
                    VarKind::Owned => ValueOwnership::Owned,
                    VarKind::Unknown => ValueOwnership::Unknown,
                },
            },
            other => other,
        }
    }

    pub(super) fn checked_argument_type(
        &self,
        ty: &CheckedType,
        mode: ParamMode,
        kind: VarKind,
    ) -> Type {
        let checked = match ty {
            CheckedType::Dyn if mode == ParamMode::Read => Type::AnyRead,
            _ => self.checked_type(ty),
        };
        Self::with_ownership_kind(checked, kind)
    }

    pub(super) fn access_for(
        &self,
        expression: &Expr,
        override_access: Option<OwnershipAccess>,
    ) -> Result<FrontendAccess, verified_ir::Diagnostic> {
        if let Some(access) = override_access {
            return Ok(frontend_access(access));
        }
        let key = self.fact_key(expression);
        match self.ownership_facts.expression_accesses.get(&key).copied() {
            Some(OwnershipAccess::Own)
                if self
                    .expression_type(expression)
                    .is_some_and(|ty| ty.is_copy()) =>
            {
                // Ctx::Move del checker describe el contexto sintáctico. Un
                // valor Copy se lee/copia realmente y no transfiere ownership.
                Ok(FrontendAccess::Read)
            }
            Some(access) => Ok(frontend_access(access)),
            None if matches!(expression, Expr::Lit(_)) => Ok(FrontendAccess::Read),
            None => Err(self.diagnostic(format!(
                "ownership no produjo un modo de acceso para la expresión {:?}",
                expression
            ))),
        }
    }
}
