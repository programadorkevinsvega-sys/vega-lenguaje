pub(super) fn value_type<'a>(context: &'a FunctionContext<'_>, id: ValueId) -> Option<&'a Type> {
    let definition = context.definitions.get(&id)?;
    context.value_types.get(definition.ty_index)
}

pub(super) fn verify_value_uses(context: &FunctionContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
    let function = context.function;
    for block in &function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            let uses = instruction_uses(&instruction.kind);
            for value in uses {
                verify_value_use(context, value, block.id, Some(index), diagnostics);
            }
        }

        let uses = match block.terminator {
            Terminator::Branch { condition, .. } => vec![condition],
            Terminator::Return(Some(value)) => vec![value],
            Terminator::Jump(_) | Terminator::Return(None) | Terminator::Unreachable => Vec::new(),
        };
        for value in uses {
            verify_value_use(
                context,
                value,
                block.id,
                Some(block.instructions.len()),
                diagnostics,
            );
        }
    }
}

fn instruction_uses(kind: &InstructionKind) -> Vec<ValueId> {
    match kind {
        InstructionKind::Const { .. } | InstructionKind::LoadCopy { .. } => Vec::new(),
        InstructionKind::Store { value, .. } => vec![*value],
        InstructionKind::Unary { operand, .. } => vec![*operand],
        InstructionKind::Binary { left, right, .. } => vec![*left, *right],
        InstructionKind::Call { args, .. } => args.clone(),
        InstructionKind::Print { value } => vec![*value],
    }
}

fn verify_value_use(
    context: &FunctionContext<'_>,
    value: ValueId,
    use_block: BlockId,
    use_instruction: Option<usize>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(definition) = context.definitions.get(&value) else {
        diagnostics.push(Diagnostic::at(
            context.function,
            use_block,
            use_instruction,
            format!("uso de ValueId {} sin definición", value.0),
        ));
        return;
    };

    let dominates = if definition.block == use_block {
        use_instruction.is_some_and(|index| definition.instruction < index)
    } else {
        context
            .dominators
            .get(use_block.0 as usize)
            .is_some_and(|set| set.contains(&definition.block))
    };

    if !dominates {
        diagnostics.push(Diagnostic::at(
            context.function,
            use_block,
            use_instruction,
            format!(
                "ValueId {} no está definido antes del uso ni domina este punto",
                value.0
            ),
        ));
    }
}

fn check_result(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    instruction: &Instruction,
    expected: Option<Type>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match (&instruction.result, expected) {
        (None, None) => {}
        (Some(result), Some(expected)) if result.ty == expected => {}
        (Some(result), Some(expected)) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "tipo declarado {:?} para ValueId {} no coincide con el tipo requerido {:?}",
                result.ty, result.id.0, expected
            ),
        )),
        (None, Some(expected)) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!("falta resultado de tipo {:?} en la instrucción", expected),
        )),
        (Some(result), None) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "la instrucción no produce resultado, pero declara ValueId {}",
                result.id.0
            ),
        )),
    }
}

#[path = "instruction_type_verifier.rs"]
mod instruction_type_verifier;

use super::low_verifier_models::FunctionContext;
use super::Instruction;
use super::{BlockId, Diagnostic, InstructionKind, Terminator, Type, ValueId};

pub(super) use instruction_type_verifier::verify_instruction_types;
