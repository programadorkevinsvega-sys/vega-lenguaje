fn transfer_block(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
) -> FlowState {
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(context, instruction, &mut state, None, block.id, index);
    }
    state
}

fn transfer_block_checked(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
    diagnostics: &mut Vec<Diagnostic>,
) -> FlowState {
    if state.incompatible_loan_merge {
        diagnostics.push(Diagnostic::at(
            context.function,
            block.id,
            None,
            "los préstamos activos no coinciden entre todos los predecesores; deben finalizar antes de unir los caminos",
        ));
    }
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(
            context,
            instruction,
            &mut state,
            Some(&mut *diagnostics),
            block.id,
            index,
        );
        if let Some(value) = instruction.result.as_ref() {
            if value.ty.is_reference()
                && !matches!(&instruction.kind, InstructionKind::Borrow { .. })
            {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    Some(index),
                    "solo Borrow puede producir valores de referencia",
                ));
            }
        }
    }
    state
}

fn transfer_instruction(
    context: &FunctionContext<'_>,
    instruction: &Instruction,
    state: &mut FlowState,
    mut diagnostics: Option<&mut Vec<Diagnostic>>,
    block: BlockId,
    index: usize,
) {
    let mut report = |message: String| {
        if let Some(target) = diagnostics.as_mut() {
            (**target).push(Diagnostic::at(
                context.function,
                block,
                Some(index),
                message,
            ));
        }
    };
    match &instruction.kind {
        InstructionKind::Const { .. } => {}
        kind if kind.is_resource_operation() => {
            report("operación Resource fuera de ResourceLowLevelModule".to_owned())
        }
        InstructionKind::LoadCopy { local } => {
            if let Some(decl) = local_decl(context.function, *local) {
                let local_state = state.locals[local.0 as usize];
                if !local_state.is_initialized() {
                    report(format!(
                        "lectura de '{}' no inicializado o posiblemente movido",
                        decl.name
                    ));
                }
                if state
                    .loans
                    .values()
                    .any(|loan| loan.local == *local && loan.kind == BorrowKind::Mutable)
                {
                    report(format!(
                        "lectura de '{}' durante un préstamo mutable",
                        decl.name
                    ));
                }
            }
        }
        InstructionKind::Store { local, .. } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            let local_state = state.locals[local.0 as usize];
            let mode = context.parameter_modes.get(local);
            // Una variable inmutable admite su inicialización única. Lo que
            // no admite es una segunda escritura después de quedar inicializada.
            if !decl.mutable && !local_state.is_definitely_uninitialized() {
                report(format!(
                    "Store sobre '{}' inmutable ya inicializado",
                    decl.name
                ));
            }
            if mode == Some(&ParamMode::Read) {
                report(format!(
                    "no se puede escribir a través del parámetro read '{}'",
                    decl.name
                ));
            }
            if mode == Some(&ParamMode::Mut) && decl.ty.is_resource() {
                report(format!("Store de reemplazo sobre el parámetro mut propietario '{}' requiere una operación de reemplazo con Drop explícito", decl.name));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!(
                    "no se puede escribir '{}' mientras existe un préstamo activo",
                    decl.name
                ));
            }
            if decl.ty.is_resource() && !local_state.is_definitely_uninitialized() {
                report(format!(
                    "el recurso '{}' debe moverse o destruirse antes de sobrescribirlo",
                    decl.name
                ));
            }

            if decl.ty.is_copy() && mode == Some(&ParamMode::Mut) {
                state.locals[local.0 as usize] = LocalState::BorrowedMut;
            } else if decl.ty.is_resource() && local_state == LocalState::MaybeInitialized {
                state.locals[local.0 as usize] = LocalState::MaybeInitialized;
            } else if decl.ty.is_resource() && local_state == LocalState::Initialized {
                // Invalid overwrite: keep the existing owner live so the
                // checked pass reports the overwrite and exit still sees it.
                state.locals[local.0 as usize] = LocalState::Initialized;
            } else {
                state.locals[local.0 as usize] = LocalState::Initialized;
            }
        }
        InstructionKind::MoveOut { local } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if !decl.ty.is_resource() {
                report(format!("MoveOut de '{}' que no es propietario", decl.name));
            }
            if context
                .parameter_modes
                .get(local)
                .is_some_and(|mode| *mode != ParamMode::Own)
            {
                report(format!(
                    "no se puede mover '{}' desde un parámetro prestado",
                    decl.name
                ));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!(
                    "no se puede mover '{}' mientras existe un préstamo activo",
                    decl.name
                ));
            }
            match state.locals[local.0 as usize] {
                LocalState::Initialized => state.locals[local.0 as usize] = LocalState::Moved,
                LocalState::MaybeInitialized => report(format!(
                    "'{}' puede estar movido o sin inicializar",
                    decl.name
                )),
                _ => report(format!(
                    "MoveOut de '{}' que no está inicializado",
                    decl.name
                )),
            }
        }
        InstructionKind::Borrow { local, kind } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if context.parameter_modes.get(local) == Some(&ParamMode::Read)
                && *kind == BorrowKind::Mutable
            {
                report(format!(
                    "no se puede crear un préstamo mut desde el parámetro read '{}'",
                    decl.name
                ));
            }
            if !state.locals[local.0 as usize].is_initialized() {
                report(format!(
                    "no se puede prestar '{}' porque no está inicializado",
                    decl.name
                ));
            }
            let active: Vec<&Loan> = state
                .loans
                .values()
                .filter(|loan| loan.local == *local)
                .collect();
            match kind {
                BorrowKind::Shared
                    if active.iter().any(|loan| loan.kind == BorrowKind::Mutable) =>
                {
                    report(format!(
                        "préstamo read incompatible con un préstamo mut activo sobre '{}'",
                        decl.name
                    ));
                }
                BorrowKind::Mutable if !decl.mutable => {
                    report(format!(
                        "préstamo mut sobre el local inmutable '{}'",
                        decl.name
                    ));
                }
                BorrowKind::Mutable if !active.is_empty() => {
                    report(format!("préstamo mut no exclusivo sobre '{}'", decl.name));
                }
                _ => {}
            }
            if let Some(result) = &instruction.result {
                state.loans.insert(
                    result.id,
                    Loan {
                        local: *local,
                        kind: *kind,
                    },
                );
            }
        }
        InstructionKind::EndBorrow { borrow } => {
            if state.loans.remove(borrow).is_none() {
                report(format!(
                    "EndBorrow de ValueId {} sin préstamo activo",
                    borrow.0
                ));
            }
        }
        InstructionKind::Drop { local } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if !decl.ty.is_resource() {
                report(format!("Drop de '{}' que no tiene ownership", decl.name));
            }
            if context
                .parameter_modes
                .get(local)
                .is_some_and(|mode| *mode != ParamMode::Own)
            {
                report(format!(
                    "no se puede liberar '{}' porque es un parámetro prestado",
                    decl.name
                ));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!(
                    "no se puede liberar '{}' mientras existe un préstamo activo",
                    decl.name
                ));
            }
            match state.locals[local.0 as usize] {
                LocalState::Initialized => state.locals[local.0 as usize] = LocalState::Dropped,
                LocalState::MaybeInitialized => report(format!(
                    "'{}' puede estar movido o sin inicializar al liberar",
                    decl.name
                )),
                _ => report(format!(
                    "liberación de '{}' sin un recurso inicializado",
                    decl.name
                )),
            }
        }
        InstructionKind::Call { args, .. } => {
            for value in args {
                if matches!(value_type(context, *value), Some(Type::Ref { .. }))
                    && !state.loans.contains_key(value)
                {
                    report(format!(
                        "uso de la referencia ValueId {} después de EndBorrow o fuera de su préstamo",
                        value.0
                    ));
                }
            }
        }
        InstructionKind::Unary { .. }
        | InstructionKind::Binary { .. }
        | InstructionKind::Print { .. } => {}
        _ => report("operación Resource fuera de ResourceLowLevelModule".to_owned()),
    }
}

