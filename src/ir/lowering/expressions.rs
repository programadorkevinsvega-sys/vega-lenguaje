use super::*;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn lower_expression(&mut self, expression: &Expr) -> Option<Expression> {
        match expression {
            Expr::Lit(Literal::Int(value)) => Some(Expression {
                ty: ScalarType::Int,
                kind: ExpressionKind::Int(*value),
            }),
            Expr::Lit(Literal::Bool(value)) => Some(Expression {
                ty: ScalarType::Bool,
                kind: ExpressionKind::Bool(*value),
            }),
            Expr::Lit(Literal::Float(_)) | Expr::Lit(Literal::Str(_)) => {
                self.errors.push(
                    "backend ASM: Float y String todavía no tienen representación nativa".into(),
                );
                None
            }
            Expr::Name(name) => match self.lookup(name) {
                Some(binding) => Some(Expression {
                    ty: binding.ty,
                    kind: ExpressionKind::Local(binding.slot),
                }),
                None => {
                    self.errors.push(format!(
                        "backend ASM: '{}' no es una variable escalar local",
                        name
                    ));
                    None
                }
            },
            Expr::Unary { op, expr } => {
                let value = self.lower_expression(expr)?;
                let ty = match op {
                    UnOp::Neg if value.ty == ScalarType::Int => ScalarType::Int,
                    UnOp::Not if value.ty == ScalarType::Bool => ScalarType::Bool,
                    _ => {
                        self.errors.push(
                            "backend ASM: operador unario incompatible con su operando".into(),
                        );
                        return None;
                    }
                };
                Some(Expression {
                    ty,
                    kind: ExpressionKind::Unary {
                        op: *op,
                        value: Box::new(value),
                    },
                })
            }
            Expr::Binary { op, lhs, rhs } => {
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    self.errors.push("backend ASM: / y % se rechazan hasta definir la semántica de división por cero y desbordamiento".into());
                    return None;
                }
                let left = self.lower_expression(lhs)?;
                let right = self.lower_expression(rhs)?;
                let ty = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul
                        if left.ty == ScalarType::Int && right.ty == ScalarType::Int =>
                    {
                        ScalarType::Int
                    }
                    BinOp::And | BinOp::Or
                        if left.ty == ScalarType::Bool && right.ty == ScalarType::Bool =>
                    {
                        ScalarType::Bool
                    }
                    BinOp::Eq | BinOp::Ne if left.ty == right.ty => ScalarType::Bool,
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                        if left.ty == ScalarType::Int && right.ty == ScalarType::Int =>
                    {
                        ScalarType::Bool
                    }
                    _ => {
                        self.errors.push(
                            "backend ASM: operación binaria fuera del subconjunto escalar".into(),
                        );
                        return None;
                    }
                };
                Some(Expression {
                    ty,
                    kind: ExpressionKind::Binary {
                        op: *op,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                })
            }
            Expr::Call { callee, args } => {
                let Expr::Name(name) = callee.as_ref() else {
                    self.errors
                        .push("backend ASM: solo se admiten llamadas directas a funciones".into());
                    return None;
                };
                let mut lowered_args = Vec::new();
                for arg in args {
                    if arg.mutable {
                        self.errors.push(
                            "backend ASM: argumentos mut no tienen lowering de préstamo en esta IR"
                                .into(),
                        );
                        return None;
                    }
                    let value = self.lower_expression(&arg.value)?;
                    lowered_args.push(value);
                }
                if name == "print" {
                    if lowered_args.len() != 1
                        || !matches!(
                            lowered_args.first().map(|arg| arg.ty),
                            Some(ScalarType::Int | ScalarType::Bool)
                        )
                    {
                        self.errors
                            .push("backend ASM: print solo admite un argumento Int o Bool".into());
                        return None;
                    }
                    let value = lowered_args.remove(0);
                    return Some(Expression {
                        ty: ScalarType::Unit,
                        kind: ExpressionKind::Print(Box::new(value)),
                    });
                }
                let Some(signature) = self.signatures.get(name) else {
                    self.errors.push(format!(
                        "backend ASM: llamada a función '{}' sin firma escalar conocida",
                        name
                    ));
                    return None;
                };
                if lowered_args.len() != signature.params.len()
                    || lowered_args
                        .iter()
                        .zip(&signature.params)
                        .any(|(arg, expected)| arg.ty != *expected)
                {
                    self.errors.push(format!(
                        "backend ASM: argumentos incompatibles para '{}'",
                        name
                    ));
                    return None;
                }
                Some(Expression {
                    ty: signature.return_type,
                    kind: ExpressionKind::Call {
                        name: name.clone(),
                        args: lowered_args,
                    },
                })
            }
            Expr::Field { .. }
            | Expr::Index { .. }
            | Expr::Try(_)
            | Expr::Await(_)
            | Expr::Lambda { .. }
            | Expr::List(_)
            | Expr::Map(_) => {
                self.errors.push("backend ASM: campos, índices, Result/Option, closures y colecciones todavía no están soportados".into());
                None
            }
        }
    }
}
