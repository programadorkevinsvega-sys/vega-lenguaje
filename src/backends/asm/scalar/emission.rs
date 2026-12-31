#[path = "functions.rs"]
mod functions;

use self::functions::emit_functions;
use super::validation::validate_module;

/// Emits the verified low-level block/SSA module. SSA values are spilled to
/// deterministic frame slots until a register allocator is implemented.
pub(super) fn generate_low_level_verified(
    module: &crate::verified_ir::ScalarLowLevelModule,
) -> Result<String, Vec<String>> {
    let symbols = validate_module(module)?;
    let (functions, needs_overflow_trap) = emit_functions(module, &symbols)?;
    let mut output = String::from(
        ".section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_bool:\n    .string \"%d\\n\"\n.text\n"
    );
    output.push_str(&functions);
    if needs_overflow_trap {
        output.push_str("\n.Lvega_overflow:\n    ud2\n");
    }
    output.push_str("\n.section .note.GNU-stack,\"\",@progbits\n");
    Ok(output)
}
