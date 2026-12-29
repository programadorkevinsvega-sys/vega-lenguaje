struct FrontendCallExpressionContext<'a> {
    function: &'a FrontendFunction,
    index: usize,
    expression: &'a FrontendExpression,
    arguments: &'a [ValueId],
    argument_modes: &'a [ParamMode],
    expected_argument_types: &'a [Type],
    receiver_mode: &'a Option<ParamMode>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

fn verify_frontend_call_expression(
    context: &mut FrontendCallExpressionContext<'_>,
    callee: &FrontendCallable,
) {
    let function = context.function;
    let index = context.index;
    let expression = context.expression;
    let arguments = context.arguments;
    let argument_modes = context.argument_modes;
    let expected_argument_types = context.expected_argument_types;
    let receiver_mode = context.receiver_mode;
    let diagnostics = &mut *context.diagnostics;

                if frontend_type_has_unknown(&expression.ty) {
                    diagnostics.push(frontend_error(
                        function,
                        "la llamada tiene un tipo de retorno sin contrato concreto",
                    ));
                }
                if arguments.len() != argument_modes.len()
                    || arguments.len() != expected_argument_types.len()
                {
                    diagnostics.push(frontend_error(
                        function,
                        "llamada sin aridad, modos y tipos esperados completos",
                    ));
                }
                for (position, argument) in arguments.iter().enumerate() {
                    check_frontend_child(function, index, *argument, diagnostics);
                    let (Some(value), Some(mode), Some(expected)) = (
                        frontend_expr(function, *argument),
                        argument_modes.get(position),
                        expected_argument_types.get(position),
                    ) else {
                        continue;
                    };
                    let wildcard_read = *expected == Type::AnyRead
                        && *mode == ParamMode::Read
                        && !frontend_type_has_unknown(&value.ty);
                    if (frontend_type_has_unknown(expected) && !wildcard_read)
                        || frontend_type_has_unknown(&value.ty)
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "el argumento {position} de la llamada no tiene tipos/contrato completamente resueltos (real: {:?}, esperado: {:?}, modo: {:?}, acceso: {:?})",
                                value.ty, expected, mode, value.access
                            ),
                        ));
                    }
                    if !wildcard_read && !frontend_matches(&value.ty, expected) {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "tipo incompatible en argumento {position} (real: {:?}, esperado: {:?})",
                                value.ty, expected
                            ),
                        ));
                    }
                    let access_matches = matches!(
                        (mode, value.access),
                        (ParamMode::Read, FrontendAccess::Read)
                            | (ParamMode::Mut, FrontendAccess::Mut)
                            | (ParamMode::Own, FrontendAccess::Own)
                    ) || (*mode == ParamMode::Own
                        && value.access == FrontendAccess::Read
                        && value.ty.is_copy());
                    if !access_matches {
                        diagnostics.push(frontend_error(
                            function,
                            format!("argumento {position} perdió su modo {mode:?} de ownership"),
                        ));
                    }
                }
                match callee {
                    FrontendCallable::Method { receiver, .. } => {
                        check_frontend_child(function, index, *receiver, diagnostics);
                        let receiver_value = frontend_expr(function, *receiver);
                        let receiver_access = receiver_value.map(|value| value.access);
                        let own_copy_receiver = *receiver_mode == Some(ParamMode::Own)
                            && receiver_access == Some(FrontendAccess::Read)
                            && receiver_value.is_some_and(|value| value.ty.is_copy());
                        let mode_matches = matches!(
                            (receiver_mode, receiver_access),
                            (Some(ParamMode::Read), Some(FrontendAccess::Read))
                                | (Some(ParamMode::Mut), Some(FrontendAccess::Mut))
                                | (Some(ParamMode::Own), Some(FrontendAccess::Own))
                        ) || own_copy_receiver;
                        if !mode_matches {
                            diagnostics.push(frontend_error(
                                function,
                                "el receptor de método perdió su modo de ownership",
                            ));
                        }
                    }
                    FrontendCallable::Value(callee_value) => {
                        check_frontend_child(function, index, *callee_value, diagnostics);
                        if let Some(callee_expr) = frontend_expr(function, *callee_value) {
                            match &callee_expr.ty {
                                Type::Function { params, result } => {
                                    if params.len() != arguments.len() {
                                        diagnostics.push(frontend_error(function, "aridad de llamada indirecta incompatible con su tipo función"));
                                    }
                                    for (argument, expected) in arguments.iter().zip(params) {
                                        if frontend_expr(function, *argument).is_none_or(|value| !frontend_matches(&value.ty, expected)) {
                                            diagnostics.push(frontend_error(function, "tipo de argumento de llamada indirecta incompatible"));
                                        }
                                    }
                                    if !frontend_matches(&expression.ty, result) {
                                        diagnostics.push(frontend_error(function, "tipo de retorno de llamada indirecta incompatible"));
                                    }
                                }
                                other => diagnostics.push(frontend_error(
                                    function,
                                    format!("la expresión invocada no tiene tipo función verificable: {:?}", other),
                                )),
                            }
                        }
                    }
                    FrontendCallable::Named(_) => {}
                }
}
