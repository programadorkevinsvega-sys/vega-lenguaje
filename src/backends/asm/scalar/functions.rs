use std::collections::HashMap;

use super::super::{offset, ARG_REGS};
#[path = "frame_layout.rs"]
mod frame_layout;
#[path = "function_output.rs"]
mod function_output;
#[path = "terminators.rs"]
mod terminators;

use self::frame_layout::frame_size;
use self::function_output::append_function;
use self::terminators::emit_terminator;

pub(super) fn emit_functions(
    module: &crate::verified_ir::Module,
    symbols: &HashMap<String, String>,
) -> Result<(String, bool), Vec<String>> {
    use crate::verified_ir::{InstructionKind as Inst, Type};

    let mut output = String::new();
    let mut needs_overflow_trap = false;
    for (function_index, function) in module.functions.iter().enumerate() {
        let asm_name = &symbols[&function.name];
        let local_count = function.locals.len();
        let value_types = function
            .blocks
            .iter()
            .flat_map(|block| block.instructions.iter())
            .filter_map(|instruction| instruction.result.as_ref())
            .map(|result| (result.id, result.ty.clone()))
            .collect::<std::collections::BTreeMap<_, _>>();
        let value_count = value_types
            .keys()
            .map(|id| id.0 as usize + 1)
            .max()
            .unwrap_or(0);
        let frame_bytes = frame_size(&function.name, local_count, value_count)?;
        let local_offset = |local: crate::verified_ir::LocalId| offset(local.0 as usize);
        let value_offset =
            |value: crate::verified_ir::ValueId| offset(local_count + value.0 as usize);
        let block_label = |block: u32| format!(".Lvega_{}_block_{}", function_index, block);
        let return_label = format!(".Lvega_{}_return", function_index);

        let mut body = String::new();
        let mut emit = |text: &str| {
            body.push_str(text);
            body.push('\n');
        };

        emit("    pushq %rbp");
        emit("    movq %rsp, %rbp");
        if frame_bytes != 0 {
            let mut allocation = String::from("    subq $");
            allocation.push_str(&frame_bytes.to_string());
            allocation.push_str(", %rsp");
            emit(&allocation);
        }
        for (index, parameter) in function.params.iter().enumerate() {
            emit(&format!(
                "    movq {}, {}(%rbp)",
                ARG_REGS[index],
                local_offset(parameter.local)
            ));
        }
        emit(&format!("    jmp {}", block_label(function.entry.0)));

        for block in &function.blocks {
            emit(&format!("{}:", block_label(block.id.0)));
            for instruction in &block.instructions {
                match &instruction.kind {
                    Inst::Const { value } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!(
                                "backend ASM: Const sin resultado en '{}'",
                                function.name
                            )]
                        })?;
                        match value {
                            crate::verified_ir::Constant::I64(value) => {
                                let mut assembly = String::from("    movabsq $");
                                assembly.push_str(&value.to_string());
                                assembly.push_str(", %rax");
                                emit(&assembly);
                            }
                            crate::verified_ir::Constant::Bool(value) => {
                                let mut assembly = String::from("    movq $");
                                assembly.push_str(&i32::from(*value).to_string());
                                assembly.push_str(", %rax");
                                emit(&assembly);
                            }
                            crate::verified_ir::Constant::F64Bits(_) => {
                                return Err(vec![format!(
                                    "backend ASM: Float aún no soportado en '{}'",
                                    function.name
                                )]);
                            }
                        }
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::LoadCopy { local } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!(
                                "backend ASM: LoadCopy sin resultado en '{}'",
                                function.name
                            )]
                        })?;
                        emit(&format!("    movq {}(%rbp), %rax", local_offset(*local)));
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::Store { local, value } => {
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*value)));
                        emit(&format!("    movq %rax, {}(%rbp)", local_offset(*local)));
                    }
                    Inst::Unary {
                        op,
                        operand,
                        integer_overflow,
                    } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!(
                                "backend ASM: Unary sin resultado en '{}'",
                                function.name
                            )]
                        })?;
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*operand)));
                        match op {
                            crate::verified_ir::UnaryOp::Not => {
                                emit("    testq %rax, %rax");
                                emit("    sete %al");
                                emit("    movzbq %al, %rax");
                            }
                            crate::verified_ir::UnaryOp::Negate => {
                                if *integer_overflow
                                    != Some(crate::verified_ir::OverflowMode::Checked)
                                {
                                    return Err(vec![format!(
                                        "backend ASM: negación Int sin política checked en '{}'",
                                        function.name
                                    )]);
                                }
                                emit("    negq %rax");
                                emit("    jo .Lvega_overflow");
                                needs_overflow_trap = true;
                            }
                        }
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::Binary {
                        op,
                        left,
                        right,
                        semantics,
                    } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!(
                                "backend ASM: Binary sin resultado en '{}'",
                                function.name
                            )]
                        })?;
                        // Los dos operandos viven en spill slots SSA. No se
                        // usa push/pop: el operando derecho podría contener una
                        // llamada y romper la alineación ABI de la pila.
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*left)));
                        emit(&format!("    movq {}(%rbp), %rcx", value_offset(*right)));
                        match op {
                            crate::verified_ir::BinaryOp::Add
                            | crate::verified_ir::BinaryOp::Subtract
                            | crate::verified_ir::BinaryOp::Multiply => {
                                if !matches!(
                                    semantics,
                                    crate::verified_ir::BinarySemantics::Integer {
                                        overflow: crate::verified_ir::OverflowMode::Checked
                                    }
                                ) {
                                    return Err(vec![format!(
                                        "backend ASM: aritmética Int sin overflow checked en '{}'",
                                        function.name
                                    )]);
                                }
                                match op {
                                    crate::verified_ir::BinaryOp::Add => {
                                        emit("    addq %rcx, %rax")
                                    }
                                    crate::verified_ir::BinaryOp::Subtract => {
                                        emit("    subq %rcx, %rax")
                                    }
                                    crate::verified_ir::BinaryOp::Multiply => {
                                        emit("    imulq %rcx, %rax")
                                    }
                                    _ => unreachable!(),
                                }
                                emit("    jo .Lvega_overflow");
                                needs_overflow_trap = true;
                            }
                            crate::verified_ir::BinaryOp::Equal
                            | crate::verified_ir::BinaryOp::NotEqual
                            | crate::verified_ir::BinaryOp::Less
                            | crate::verified_ir::BinaryOp::LessEqual
                            | crate::verified_ir::BinaryOp::Greater
                            | crate::verified_ir::BinaryOp::GreaterEqual => {
                                emit("    cmpq %rcx, %rax");
                                let set_instruction = match op {
                                    crate::verified_ir::BinaryOp::Equal => "sete",
                                    crate::verified_ir::BinaryOp::NotEqual => "setne",
                                    crate::verified_ir::BinaryOp::Less => "setl",
                                    crate::verified_ir::BinaryOp::LessEqual => "setle",
                                    crate::verified_ir::BinaryOp::Greater => "setg",
                                    crate::verified_ir::BinaryOp::GreaterEqual => "setge",
                                    _ => unreachable!(),
                                };
                                emit(&format!("    {} %al", set_instruction));
                                emit("    movzbq %al, %rax");
                            }
                            crate::verified_ir::BinaryOp::And
                            | crate::verified_ir::BinaryOp::Or => {
                                return Err(vec![
                                    "backend ASM: And/Or requiere short-circuit bajado a CFG"
                                        .into(),
                                ]);
                            }
                        }
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::Call { callee, args } => {
                        let target = symbols.get(callee).ok_or_else(|| {
                            vec![format!(
                                "backend ASM: llamada a símbolo no definido '{}'",
                                callee
                            )]
                        })?;
                        let callee_function = module
                            .functions
                            .iter()
                            .find(|candidate| candidate.name == *callee)
                            .ok_or_else(|| {
                                vec![format!("backend ASM: firma ausente para '{}'", callee)]
                            })?;
                        if args.len() != callee_function.params.len() || args.len() > ARG_REGS.len()
                        {
                            return Err(vec![format!(
                                "backend ASM: aridad incompatible en llamada a '{}'",
                                callee
                            )]);
                        }
                        for (index, argument) in args.iter().enumerate() {
                            emit(&format!(
                                "    movq {}(%rbp), {}",
                                value_offset(*argument),
                                ARG_REGS[index]
                            ));
                        }
                        emit(&format!("    call {}", target));
                        if let Some(result) = &instruction.result {
                            emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                        }
                    }
                    Inst::Print { value } => {
                        let value_type = value_types.get(value).ok_or_else(|| {
                            vec![format!(
                                "backend ASM: tipo de Print ausente para ValueId {}",
                                value.0
                            )]
                        })?;
                        let format_label = match value_type {
                            Type::I64 => ".Lvega_fmt_int",
                            Type::Bool => ".Lvega_fmt_bool",
                            _ => {
                                return Err(vec!["backend ASM: Print solo admite Int/Bool".into()])
                            }
                        };
                        emit(&format!("    movq {}(%rbp), %rsi", value_offset(*value)));
                        emit(&format!("    leaq {}(%rip), %rdi", format_label));
                        emit("    xorl %eax, %eax");
                        emit("    call printf@PLT");
                        emit("    xorl %eax, %eax");
                    }
                    Inst::MoveOut { .. }
                    | Inst::Borrow { .. }
                    | Inst::EndBorrow { .. }
                    | Inst::Drop { .. } => {
                        return Err(vec![format!(
                            "backend ASM: instrucción de ownership {:?} fuera del subset scalar",
                            instruction.kind
                        )]);
                    }
                    _ => {
                        return Err(vec![format!(
                            "backend ASM: instrucción de ownership {:?} fuera del subset scalar",
                            instruction.kind
                        )]);
                    }
                }
            }

            emit_terminator(
                &block.terminator,
                value_offset,
                block_label,
                &return_label,
                &mut emit,
            );
        }

        emit(&format!("{}:", return_label));
        emit("    leave");
        emit("    ret");
        drop(emit);
        append_function(&mut output, asm_name, &body);
    }

    Ok((output, needs_overflow_trap))
}
