use crate::ast;
use crate::ast::{Expr, Literal};
use crate::checker::OwnershipAccess;
use crate::verified_ir;
use crate::verified_ir::{
    FrontendBinaryOp, FrontendCallable, FrontendExpressionKind, Type, ValueId,
};

use super::FunctionLowerer;
use super::{FrontendExpression, FrontendLocal, LocalId};

impl<'a> FunctionLowerer<'a> {
    pub(super) fn lower_expression(
        &mut self,
        expression: &Expr,
        access_override: Option<OwnershipAccess>,
    ) -> Option<ValueId> {
        let ty = match self.expression_type(expression) {
            Some(ty) => ty,
            None => match expression {
                Expr::Name(name) => self
                    .lookup_local(name)
                    .and_then(|local| self.locals.get(local.0 as usize))
                    .map(|local| local.ty.clone())
                    .unwrap_or_else(|| Type::Unknown(format!("símbolo {name}"))),
                _ => {
                    self.errors.push(self.diagnostic(format!(
                        "typeck no produjo el tipo de la expresión {:?}",
                        expression
                    )));
                    return None;
                }
            },
        };
        let access = match self.access_for(expression, access_override) {
            Ok(access) => access,
            Err(error) => {
                self.errors.push(error);
                return None;
            }
        };
        let kind = match expression {
            Expr::Lit(Literal::Bool(value)) => FrontendExpressionKind::Bool(*value),
            Expr::Lit(Literal::Int(value)) => FrontendExpressionKind::I64(*value),
            Expr::Lit(Literal::Float(value)) => FrontendExpressionKind::F64Bits(value.to_bits()),
            Expr::Lit(Literal::Str(value)) => FrontendExpressionKind::String(value.clone()),
            Expr::Name(name) => match self.lookup_local(name) {
                Some(local) => FrontendExpressionKind::Local(local),
                None => FrontendExpressionKind::Symbol(name.clone()),
            },
            Expr::Unary { op, expr } => {
                let operand = self.lower_expression(expr, None)?;
                FrontendExpressionKind::Unary {
                    op: match op {
                        ast::UnOp::Neg => verified_ir::UnaryOp::Negate,
                        ast::UnOp::Not => verified_ir::UnaryOp::Not,
                    },
                    operand,
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let left = self.lower_expression(lhs, None)?;
                let right = self.lower_expression(rhs, None)?;
                FrontendExpressionKind::Binary {
                    op: match op {
                        ast::BinOp::Add => FrontendBinaryOp::Add,
                        ast::BinOp::Sub => FrontendBinaryOp::Sub,
                        ast::BinOp::Mul => FrontendBinaryOp::Mul,
                        ast::BinOp::Div => FrontendBinaryOp::Div,
                        ast::BinOp::Rem => FrontendBinaryOp::Rem,
                        ast::BinOp::Eq => FrontendBinaryOp::Eq,
                        ast::BinOp::Ne => FrontendBinaryOp::Ne,
                        ast::BinOp::Lt => FrontendBinaryOp::Lt,
                        ast::BinOp::Le => FrontendBinaryOp::Le,
                        ast::BinOp::Gt => FrontendBinaryOp::Gt,
                        ast::BinOp::Ge => FrontendBinaryOp::Ge,
                        ast::BinOp::And => FrontendBinaryOp::And,
                        ast::BinOp::Or => FrontendBinaryOp::Or,
                    },
                    left,
                    right,
                }
            }
            Expr::Call { callee, args } => {
                let (callable, receiver_mode) = match &**callee {
                    Expr::Name(name) => match self.lookup_local(name) {
                        Some(_) => (
                            FrontendCallable::Value(
                                self.lower_expression(callee, Some(OwnershipAccess::Read))?,
                            ),
                            None,
                        ),
                        None => (FrontendCallable::Named(name.clone()), None),
                    },
                    Expr::Field {
                        obj: namespace,
                        name,
                    } if matches!(&**namespace, Expr::Name(module) if self.module_names.contains(module) && self.lookup_local(module).is_none()) =>
                    {
                        let Expr::Name(module) = &**namespace else {
                            unreachable!("la guarda anterior exige un nombre de módulo");
                        };
                        (FrontendCallable::Named(format!("{module}::{name}")), None)
                    }
                    Expr::Field { obj, name } => {
                        let receiver = self.lower_expression(obj, None)?;
                        let mode = match self.mode_for_access(obj) {
                            Ok(mode) => mode,
                            Err(error) => {
                                self.errors.push(error);
                                return None;
                            }
                        };
                        (
                            FrontendCallable::Method {
                                receiver,
                                name: name.clone(),
                            },
                            Some(mode),
                        )
                    }
                    other => (
                        FrontendCallable::Value(self.lower_expression(other, None)?),
                        None,
                    ),
                };
                let mut arguments = Vec::new();
                let mut argument_modes = Vec::new();
                let mut expected_argument_types = Vec::new();
                for argument in args {
                    let value = self.lower_expression(&argument.value, None)?;
                    let mode = match self.mode_for_access(&argument.value) {
                        Ok(mode) => mode,
                        Err(error) => {
                            self.errors.push(error);
                            return None;
                        }
                    };
                    let argument_key = self.fact_key(&argument.value);
                    let expected = match (
                        self.type_facts.expected_argument_types.get(&argument_key),
                        self.type_facts.expected_argument_kinds.get(&argument_key),
                    ) {
                        (Some(ty), Some(kind)) => self.checked_argument_type(ty, mode, *kind),
                        _ => {
                            self.errors.push(self.diagnostic(
                                "typeck no conservó el tipo y la clasificación del argumento de llamada",
                            ));
                            return None;
                        }
                    };
                    arguments.push(value);
                    argument_modes.push(mode);
                    expected_argument_types.push(expected);
                }
                FrontendExpressionKind::Call {
                    callee: callable,
                    arguments,
                    argument_modes,
                    expected_argument_types,
                    receiver_mode,
                }
            }
            Expr::Field { obj, name } => {
                let base = self.lower_expression(obj, Some(OwnershipAccess::Read))?;
                FrontendExpressionKind::Field {
                    base,
                    name: name.clone(),
                }
            }
            Expr::Index { obj, index } => {
                let base = self.lower_expression(obj, Some(OwnershipAccess::Read))?;
                let index = self.lower_expression(index, None)?;
                FrontendExpressionKind::Index { base, index }
            }
            Expr::Try(inner) => FrontendExpressionKind::Try(self.lower_expression(inner, None)?),
            Expr::Await(inner) => {
                FrontendExpressionKind::Await(self.lower_expression(inner, None)?)
            }
            Expr::Lambda { params, body } => {
                self.push_scope();
                for parameter in params {
                    let ty = self.local_type_from_facts(parameter);
                    self.add_local(parameter, ty, false, None);
                }
                let body = self.lower_expression(body, None)?;
                self.pop_scope();
                FrontendExpressionKind::Lambda {
                    parameters: params.clone(),
                    body,
                }
            }
            Expr::List(items) => {
                let mut lowered = Vec::new();
                for item in items {
                    lowered.push(self.lower_expression(item, None)?);
                }
                FrontendExpressionKind::List(lowered)
            }
            Expr::Map(entries) => {
                let mut lowered = Vec::new();
                for (key, value) in entries {
                    lowered.push((
                        self.lower_expression(key, None)?,
                        self.lower_expression(value, None)?,
                    ));
                }
                FrontendExpressionKind::Map(lowered)
            }
        };
        let id = ValueId(self.expressions.len() as u32);
        let needs_temporary = ty.is_resource()
            && !matches!(
                &kind,
                FrontendExpressionKind::Local(_)
                    | FrontendExpressionKind::Field { .. }
                    | FrontendExpressionKind::Index { .. }
            );
        self.expressions.push(FrontendExpression {
            id,
            ty: ty.clone(),
            access,
            kind,
        });
        if needs_temporary {
            let local = LocalId(self.locals.len() as u32);
            self.locals.push(FrontendLocal {
                id: local,
                name: format!("$tmp_{}", id.0),
                ty,
                mutable: true,
                parameter: None,
            });
            self.temporary_values.push((id, local));
        }
        Some(id)
    }
}
