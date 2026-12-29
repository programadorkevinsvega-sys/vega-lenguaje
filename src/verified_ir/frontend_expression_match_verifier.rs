include!("frontend_call_expression_verifier.rs");

fn verify_frontend_expression(
    function: &FrontendFunction,
    index: usize,
    expression: &FrontendExpression,
    diagnostics: &mut Vec<Diagnostic>,
) {
        match &expression.kind {
            FrontendExpressionKind::Bool(_) if expression.ty != Type::Bool => {
                diagnostics.push(frontend_error(function, "literal Bool con tipo incorrecto"));
            }
            FrontendExpressionKind::I64(_) if expression.ty != Type::I64 => {
                diagnostics.push(frontend_error(function, "literal Int con tipo incorrecto"));
            }
            FrontendExpressionKind::F64Bits(_) if expression.ty != Type::F64 => {
                diagnostics.push(frontend_error(
                    function,
                    "literal Float con tipo incorrecto",
                ));
            }
            FrontendExpressionKind::String(_)
                if frontend_head(&expression.ty) != Some("String") =>
            {
                diagnostics.push(frontend_error(
                    function,
                    "literal String con tipo incorrecto",
                ));
            }
            FrontendExpressionKind::Local(local_id) => {
                if let Some(local) = function.locals.get(local_id.0 as usize) {
                    if !frontend_matches(&expression.ty, &local.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            format!("tipo de lectura inconsistente para '{}'", local.name),
                        ));
                    }
                    if expression.access == FrontendAccess::Mut
                        && !local.mutable
                        && !matches!(local.parameter, Some(ParamMode::Mut | ParamMode::Own))
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!("préstamo mut de '{}' sin mutabilidad", local.name),
                        ));
                    }
                    if expression.access == FrontendAccess::Own
                        && (local.ty.is_reference()
                            || frontend_type_has_unknown(&local.ty)
                            || matches!(local.parameter, Some(ParamMode::Read | ParamMode::Mut)))
                    {
                        diagnostics.push(frontend_error(function, format!(
                            "no se puede mover la vista, un tipo desconocido o el parámetro prestado '{}'",
                            local.name
                        )));
                    }
                    if expression.access == FrontendAccess::Mut
                        && frontend_type_has_unknown(&local.ty)
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "no se puede prestar mut el tipo desconocido '{}'",
                                local.name
                            ),
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(function, "lectura de LocalId inexistente"));
                }
            }
            FrontendExpressionKind::Unary { op, operand } => {
                check_frontend_child(function, index, *operand, diagnostics);
                if let Some(value) = frontend_expr(function, *operand) {
                    let valid = match op {
                        UnaryOp::Not => value.ty == Type::Bool && expression.ty == Type::Bool,
                        UnaryOp::Negate => {
                            frontend_head(&value.ty) == frontend_head(&expression.ty)
                                && matches!(frontend_head(&value.ty), Some("Int" | "Float"))
                        }
                    };
                    if !valid {
                        diagnostics.push(frontend_error(
                            function,
                            "operación unaria con tipos incompatibles",
                        ));
                    }
                }
            }
            FrontendExpressionKind::Binary { op, left, right } => {
                check_frontend_child(function, index, *left, diagnostics);
                check_frontend_child(function, index, *right, diagnostics);
                if let (Some(lhs), Some(rhs)) = (
                    frontend_expr(function, *left),
                    frontend_expr(function, *right),
                ) {
                    let lh = frontend_head(&lhs.ty);
                    let rh = frontend_head(&rhs.ty);
                    let valid = match op {
                        FrontendBinaryOp::And | FrontendBinaryOp::Or => {
                            lh == Some("Bool") && rh == Some("Bool") && expression.ty == Type::Bool
                        }
                        FrontendBinaryOp::Eq | FrontendBinaryOp::Ne => {
                            frontend_matches(&lhs.ty, &rhs.ty) && expression.ty == Type::Bool
                        }
                        FrontendBinaryOp::Lt
                        | FrontendBinaryOp::Le
                        | FrontendBinaryOp::Gt
                        | FrontendBinaryOp::Ge => {
                            lh == rh
                                && matches!(lh, Some("Int" | "Float"))
                                && expression.ty == Type::Bool
                        }
                        FrontendBinaryOp::Add if lh == Some("String") => {
                            rh == Some("String") && frontend_head(&expression.ty) == Some("String")
                        }
                        FrontendBinaryOp::Add
                        | FrontendBinaryOp::Sub
                        | FrontendBinaryOp::Mul
                        | FrontendBinaryOp::Div
                        | FrontendBinaryOp::Rem => {
                            lh == rh
                                && matches!(lh, Some("Int" | "Float"))
                                && frontend_head(&expression.ty) == lh
                        }
                    };
                    if !valid {
                        diagnostics.push(frontend_error(
                            function,
                            "operación binaria con tipos incompatibles",
                        ));
                    }
                }
            }
            FrontendExpressionKind::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } => {
                let mut context = FrontendCallExpressionContext {
                    function,
                    index,
                    expression,
                    arguments,
                    argument_modes,
                    expected_argument_types,
                    receiver_mode,
                    diagnostics,
                };
                verify_frontend_call_expression(&mut context, callee);
            }
            FrontendExpressionKind::Field { base, .. } => {
                check_frontend_child(function, index, *base, diagnostics)
            }
            FrontendExpressionKind::Index {
                base,
                index: index_value,
            } => {
                check_frontend_child(function, index, *base, diagnostics);
                check_frontend_child(function, index, *index_value, diagnostics);
                match (
                    frontend_expr(function, *base),
                    frontend_expr(function, *index_value),
                ) {
                    (Some(base), Some(index_value)) => {
                        let valid_key = match &base.ty {
                            Type::Vega { head, .. } if head == "List" => {
                                frontend_head(&index_value.ty) == Some("Int")
                            }
                            Type::Vega { head, args, .. } if head == "Map" => {
                                args.first().is_some_and(|key_type| {
                                    !frontend_type_has_unknown(key_type)
                                        && !frontend_type_has_unknown(&index_value.ty)
                                        && frontend_matches(&index_value.ty, key_type)
                                })
                            }
                            _ => false,
                        };
                        if !valid_key {
                            diagnostics.push(frontend_error(
                                function,
                                format!(
                                    "la clave {:?} no coincide con el tipo de índice de {:?}",
                                    index_value.ty, base.ty
                                ),
                            ));
                        }
                    }
                    _ => diagnostics.push(frontend_error(
                        function,
                        "el índice frontend referencia una expresión inexistente",
                    )),
                }
            }
            FrontendExpressionKind::Try(inner) | FrontendExpressionKind::Await(inner) => {
                check_frontend_child(function, index, *inner, diagnostics)
            }
            FrontendExpressionKind::Lambda { body, .. } => {
                check_frontend_child(function, index, *body, diagnostics)
            }
            FrontendExpressionKind::List(items) => {
                for item in items {
                    check_frontend_child(function, index, *item, diagnostics);
                }
            }
            FrontendExpressionKind::Map(items) => {
                for (key, value) in items {
                    check_frontend_child(function, index, *key, diagnostics);
                    check_frontend_child(function, index, *value, diagnostics);
                }
            }
            FrontendExpressionKind::Bool(_)
            | FrontendExpressionKind::I64(_)
            | FrontendExpressionKind::F64Bits(_)
            | FrontendExpressionKind::String(_)
            | FrontendExpressionKind::Symbol(_) => {}
        }
}
