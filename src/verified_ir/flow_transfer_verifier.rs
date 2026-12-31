pub(super) fn transfer_block(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
) -> FlowState {
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(context, instruction, &mut state, None, block.id, index);
    }
    state
}

pub(super) fn transfer_block_checked(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
    diagnostics: &mut Vec<Diagnostic>,
) -> FlowState {
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(
            context,
            instruction,
            &mut state,
            Some(&mut *diagnostics),
            block.id,
            index,
        );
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
        InstructionKind::LoadCopy { local } => {
            if let Some(decl) = local_decl(context.function, *local) {
                if !state.locals[local.0 as usize].is_initialized() {
                    report(format!(
                        "lectura de '{}' no inicializado o posiblemente movido",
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
            state.locals[local.0 as usize] = LocalState::Initialized;
        }
        InstructionKind::Call { .. }
        | InstructionKind::Unary { .. }
        | InstructionKind::Binary { .. }
        | InstructionKind::Print { .. } => {}
    }
}

use super::super::frontend_support_and_binary::local_decl;
use super::super::low_verifier_models::{FlowState, FunctionContext, LocalState};
use super::super::{BasicBlock, BlockId, Diagnostic, Instruction, InstructionKind, ParamMode};
