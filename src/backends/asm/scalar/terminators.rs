use crate::verified_ir::{Terminator, ValueId};

pub(super) fn emit_terminator(
    terminator: &Terminator,
    value_offset: impl Fn(ValueId) -> isize,
    block_label: impl Fn(u32) -> String,
    return_label: &str,
    emit: &mut impl FnMut(&str),
) {
    match terminator {
        Terminator::Jump(target) => emit(&format!("    jmp {}", block_label(target.0))),
        Terminator::Branch {
            condition,
            then_block,
            else_block,
        } => {
            emit(&format!(
                "    movq {}(%rbp), %rax",
                value_offset(*condition)
            ));
            emit("    testq %rax, %rax");
            emit(&format!("    jne {}", block_label(then_block.0)));
            emit(&format!("    jmp {}", block_label(else_block.0)));
        }
        Terminator::Return(value) => {
            if let Some(value) = value {
                emit(&format!("    movq {}(%rbp), %rax", value_offset(*value)));
            } else {
                emit("    xorl %eax, %eax");
            }
            emit(&format!("    jmp {}", return_label));
        }
        Terminator::Unreachable => emit("    ud2"),
    }
}
