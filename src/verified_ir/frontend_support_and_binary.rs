fn valid_type(ty: &Type) -> bool {
    match ty {
        Type::Resource(name) => !name.trim().is_empty(),
        Type::Vega {
            head,
            args,
            ownership,
        } => {
            !head.trim().is_empty()
                && *ownership != ValueOwnership::Unknown
                && args.iter().all(valid_type)
        }
        Type::Function { params, result } => params.iter().all(valid_type) && valid_type(result),
        Type::Unknown(_) => false,
        Type::AnyRead => true,
        Type::Ref { pointee, .. } => {
            !matches!(pointee.as_ref(), Type::Unit | Type::Ref { .. }) && valid_type(pointee)
        }
        Type::Unit | Type::Bool | Type::I64 | Type::F64 | Type::String => true,
    }
}

fn local_decl(function: &Function, local: LocalId) -> Option<&LocalDecl> {
    function.locals.get(local.0 as usize)
}

fn verify_call_aliasing(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    args: &[ValueId],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: BTreeMap<LocalId, BorrowKind> = BTreeMap::new();
    for value in args {
        let Some(loan) = context.borrow_sources.get(value) else {
            continue;
        };
        if let Some(previous_kind) = seen.get(&loan.local) {
            if loan.kind == BorrowKind::Mutable || *previous_kind == BorrowKind::Mutable {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!(
                        "llamada con aliasing incompatible: más de un argumento presta el local {} y al menos uno es mut",
                        loan.local.0
                    ),
                ));
            }
        } else {
            seen.insert(loan.local, loan.kind);
        }
    }
}

struct BinaryCheck<'a> {
    op: BinaryOp,
    left: Option<&'a Type>,
    right: Option<&'a Type>,
    semantics: BinarySemantics,
}

fn verify_binary_type(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    check: BinaryCheck<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    let BinaryCheck {
        op,
        left,
        right,
        semantics,
    } = check;
    let result = match (op, left, right, semantics) {
        (
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::Integer { .. },
        ) => Some(Type::I64),
        (
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::F64),
        (
            BinaryOp::And | BinaryOp::Or,
            Some(Type::Bool),
            Some(Type::Bool),
            BinarySemantics::Boolean,
        ) => Some(Type::Bool),
        (
            BinaryOp::Equal | BinaryOp::NotEqual,
            Some(left),
            Some(right),
            BinarySemantics::Equality,
        ) if left == right && left.is_copy() && !left.is_reference() => Some(Type::Bool),
        (
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::IntegerComparison,
        ) => Some(Type::Bool),
        (
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::Bool),
        _ => None,
    };

    if result.is_none() {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "operación binaria {:?} no admite {:?} y {:?} con semántica {:?}",
                op, left, right, semantics
            ),
        ));
    }
    result
}

fn verify_owned_temporaries(context: &FunctionContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
    for block in &context.function.blocks {
        let mut defined_here = BTreeSet::new();
        let mut consumed_here = BTreeSet::new();

        for (index, instruction) in block.instructions.iter().enumerate() {
            if let Some(result) = &instruction.result {
                if result.ty.is_resource() {
                    defined_here.insert(result.id);
                }
            }

            match &instruction.kind {
                InstructionKind::Store { value, .. } => {
                    consume_owned_value(
                        context,
                        block.id,
                        Some(index),
                        *value,
                        &mut consumed_here,
                        diagnostics,
                    );
                }
                InstructionKind::Call { callee, args } => {
                    if let Some(signature) = context.signatures.get(callee) {
                        for (argument, (_, mode)) in args.iter().zip(&signature.params) {
                            if *mode == ParamMode::Own {
                                consume_owned_value(
                                    context,
                                    block.id,
                                    Some(index),
                                    *argument,
                                    &mut consumed_here,
                                    diagnostics,
                                );
                            }
                        }
                    }
                }
                InstructionKind::Const { .. }
                | InstructionKind::LoadCopy { .. }
                | InstructionKind::MoveOut { .. }
                | InstructionKind::Borrow { .. }
                | InstructionKind::EndBorrow { .. }
                | InstructionKind::Unary { .. }
                | InstructionKind::Binary { .. }
                | InstructionKind::Print { .. }
                | InstructionKind::Drop { .. } => {}
                _ => {}
            }
        }

        if let Terminator::Return(Some(value)) = block.terminator {
            consume_owned_value(
                context,
                block.id,
                None,
                value,
                &mut consumed_here,
                diagnostics,
            );
        }

        for value in defined_here.difference(&consumed_here) {
            diagnostics.push(Diagnostic::at(
                context.function,
                block.id,
                None,
                format!(
                    "el temporal propietario ValueId {} no se transfiere, retorna ni destruye",
                    value.0
                ),
            ));
        }
    }
}

fn consume_owned_value(
    context: &FunctionContext<'_>,
    block: BlockId,
    instruction: Option<usize>,
    value: ValueId,
    consumed: &mut BTreeSet<ValueId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(ty) = value_type(context, value) else {
        return;
    };
    if !ty.is_resource() {
        return;
    }
    let Some(definition) = context.definitions.get(&value) else {
        return;
    };
    if definition.block != block {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            instruction,
            format!(
                "el temporal propietario ValueId {} cruza bloques; almacénelo en un local antes del salto",
                value.0
            ),
        ));
    }
    if !consumed.insert(value) {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            instruction,
            format!(
                "el temporal propietario ValueId {} se consume más de una vez",
                value.0
            ),
        ));
    }
}
