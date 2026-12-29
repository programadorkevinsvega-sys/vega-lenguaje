//! Backend x86-64 System V/Linux. Emite GNU assembler AT&T directamente
//! desde la IR tipada; nunca genera ni analiza código C.
use std::collections::HashMap;

pub(crate) const ARG_REGS: [&str; 6] = ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9"];

pub(crate) fn symbol(name: &str) -> String {
    if name == "main" {
        return "main".into();
    }
    let suffix = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    format!("vega_{suffix}")
}

fn offset(slot: usize) -> isize {
    -8 * (slot as isize + 1)
}

/// Emite ensamblador desde la IR low-level CFG/SSA verificada para escalares;
/// conserva rutas verificadas separadas para recursos que aún no bajan a ella.
/// Backend entry point that receives the same concrete Drop plans as C.
/// x86-64 ASM currently implements only scalar Copy values, so any owner plan
/// is rejected rather than bypassing verified destruction semantics.
#[cfg(test)]
pub fn generate_verified_with_drop_plans(
    module: &crate::verified_ir::Module,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    let frontend = module
        .frontend
        .as_ref()
        .ok_or_else(|| vec!["backend ASM requiere la IR frontend verificada".into()])?;
    let resources = crate::resource_ir::lower_and_verify(frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<_>>()
    })?;
    generate_verified_with_resources(module, &resources, drop_plans)
}

/// ASM consumes the same canonical Resource SSA and rejects owner identities
/// until its native owner/Drop lowering is implemented.
#[cfg(test)]
pub fn generate_verified_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    generate_with_resources(module, resources, drop_plans, true)
}

fn generate_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    verify_binding: bool,
) -> Result<String, Vec<String>> {
    let metadata = &resources.metadata;
    {
        if metadata.declarations.iter().any(|declaration| {
            declaration.kind == crate::resource_ir::ResourceDeclarationKind::Extern
        }) {
            return Err(vec![
                "backend ASM: no se admite FFI ni bloques extern en esta etapa".into(),
            ]);
        }
        if metadata.declarations.iter().any(|declaration| {
            !matches!(
                declaration.kind,
                crate::resource_ir::ResourceDeclarationKind::Struct
                    | crate::resource_ir::ResourceDeclarationKind::Impl
            )
        }) {
            return Err(metadata
                .declarations
                .iter()
                .filter(|declaration| {
                    !matches!(
                        declaration.kind,
                        crate::resource_ir::ResourceDeclarationKind::Struct
                            | crate::resource_ir::ResourceDeclarationKind::Impl
                    )
                })
                .map(|declaration| {
                    format!(
                    "backend ASM: {:?} '{}' todavía no tiene representación en la IR scalar SSA",
                    declaration.kind, declaration.name
                )
                })
                .collect());
        }
        if !metadata.borrow_contracts.is_empty() {
            return Err(vec![
                "backend ASM: los contratos de retorno prestado requieren metadatos de préstamo low-level".into(),
            ]);
        }
    }
    let binding_errors = if verify_binding {
        crate::verified_ir::verify_with_resources(module, resources)
    } else {
        crate::verified_ir::verify(module).and_then(|()| {
            crate::resource_ir::verify(resources).map_err(|errors| {
                errors
                    .into_iter()
                    .map(|error| crate::verified_ir::Diagnostic {
                        function: error.function,
                        block: None,
                        instruction: None,
                        message: format!("Resource SSA inválida: {}", error.message),
                    })
                    .collect()
            })
        })
    };
    binding_errors.map_err(|errors| {
        errors
            .into_iter()
            .map(|error| {
                format!(
                    "backend ASM: IR/OwnerId no verificada en '{}': {}",
                    error.function, error.message
                )
            })
            .collect::<Vec<_>>()
    })?;
    let lowered_for_emission;
    let low_level = if let Some(low_level) = module.resource_low_level.as_ref() {
        low_level
    } else {
        lowered_for_emission = crate::resource_ir::lower_to_low_level(resources);
        &lowered_for_emission
    };
    // Resource SSA also carries scalar evaluation/assignment instructions.
    // Their presence alone does not select the Resource runtime emitter: doing
    // so routed ordinary scalar programs to a backend that correctly requires
    // at least one owned resource representation.
    let has_resource_values = resources.functions.iter().any(|function| {
        function.values.iter().any(|value| value.ty.is_resource())
            || !function.owner_model.definitions.is_empty()
    });
    if has_resource_values || !drop_plans.is_empty() {
        return crate::asm_string_codegen::generate(low_level, drop_plans);
    }
    if resources
        .functions
        .iter()
        .any(|function| !function.owner_model.definitions.is_empty())
    {
        return Err(vec![
            "backend ASM: no implementado: Resource SSA contiene OwnerId que aún no tienen lowering nativo; se rechaza sin reconstruir identidades".into()
        ]);
    }
    if !drop_plans.is_empty() {
        let roots = drop_plans
            .keys()
            .map(|root| format!("{root:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(vec![format!(
            "backend ASM: no puede bajar Drop glue propietario; planes requeridos: {roots}"
        )]);
    }
    if verify_binding {
        let lowered = crate::verified_ir::lower_scalar_frontend(module).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| {
                    format!(
                        "backend ASM: lowering SSA de '{}' falló: {}",
                        error.function, error.message
                    )
                })
                .collect::<Vec<_>>()
        })?;
        return generate_low_level_verified(&lowered);
    }
    Err(vec![
        "backend ASM: falta una SSA escalar previamente verificada; no se vuelve a bajar Module.frontend durante codegen".into(),
    ])
}

/// Production ASM entry point for the same canonical verified backend input
/// used by C. Scalar SSA and Resource SSA cannot be mixed with separately
/// lowered ownership or Drop data at this boundary.
pub fn generate_from_verified_backend(
    backend: &crate::verified_backend::VerifiedBackendModule,
) -> Result<String, Vec<String>> {
    if let Some(scalar_ssa) = backend.scalar_ssa() {
        return generate_low_level_verified(scalar_ssa);
    }
    generate_with_resources(
        backend.source(),
        backend.resources(),
        backend.drop_plans(),
        false,
    )
}

/// Emits the verified low-level block/SSA module. SSA values are spilled to
/// deterministic frame slots until a register allocator is implemented.
fn generate_low_level_verified(module: &crate::verified_ir::Module) -> Result<String, Vec<String>> {
    use crate::verified_ir::{InstructionKind as Inst, Terminator as Term, Type};

    crate::verified_ir::verify(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| {
                format!(
                    "backend ASM: IR low-level no verificada en '{}': {}",
                    error.function, error.message
                )
            })
            .collect::<Vec<_>>()
    })?;
    if module.functions.is_empty() {
        return Err(vec![
            "backend ASM: el módulo low-level no contiene funciones".into(),
        ]);
    }

    let mut symbols = HashMap::new();
    let mut used_symbols = HashMap::new();
    for function in &module.functions {
        let asm_symbol = symbol(&function.name);
        if symbols
            .insert(function.name.clone(), asm_symbol.clone())
            .is_some()
            || used_symbols
                .insert(asm_symbol.clone(), function.name.clone())
                .is_some()
        {
            return Err(vec![format!(
                "backend ASM: colisión de símbolo para '{}'",
                function.name
            )]);
        }
        if function.params.len() > ARG_REGS.len()
            || function
                .params
                .iter()
                .any(|parameter| parameter.mode != crate::verified_ir::ParamMode::Read)
        {
            return Err(vec![format!(
                "backend ASM: parámetros fuera del ABI scalar read en '{}'",
                function.name
            )]);
        }
        if !matches!(function.return_type, Type::Unit | Type::I64 | Type::Bool)
            || function
                .locals
                .iter()
                .any(|local| !matches!(local.ty, Type::I64 | Type::Bool))
        {
            return Err(vec![format!(
                "backend ASM: tipos fuera del subset Int/Bool/Unit en '{}'",
                function.name
            )]);
        }
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }
    let main = module
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec![
            "backend ASM: main debe recibir cero parámetros y retornar Unit o Int".into(),
        ]);
    }

    let mut output = String::from(
        ".section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_bool:\n    .string \"%d\\n\"\n.text\n"
    );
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
        let slot_count = local_count.checked_add(value_count).ok_or_else(|| {
            vec![format!(
                "backend ASM: frame size overflow en '{}'",
                function.name
            )]
        })?;
        let frame_bytes = slot_count.saturating_mul(8).div_ceil(16) * 16;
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

            match &block.terminator {
                Term::Jump(target) => emit(&format!("    jmp {}", block_label(target.0))),
                Term::Branch {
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
                Term::Return(value) => {
                    if let Some(value) = value {
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*value)));
                    } else {
                        emit("    xorl %eax, %eax");
                    }
                    emit(&format!("    jmp {}", return_label));
                }
                Term::Unreachable => emit("    ud2"),
            }
        }

        emit(&format!("{}:", return_label));
        emit("    leave");
        emit("    ret");
        drop(emit);
        output.push_str(&format!(
            "\n.globl {}\n.type {}, @function\n{}:\n",
            asm_name, asm_name, asm_name
        ));
        output.push_str(&body);
        output.push_str(&format!(".size {}, .-{}\n", asm_name, asm_name));
    }

    if needs_overflow_trap {
        output.push_str("\n.Lvega_overflow:\n    ud2\n");
    }
    output.push_str("\n.section .note.GNU-stack,\"\",@progbits\n");
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};
    use std::process::Command;

    #[test]
    fn resource_dispatch_uses_verified_resource_types_without_frontend_expressions() {
        let module = lower_verified_source(
            "fn main():\n    var values: Map[Int, Int] = {1: 2}\n    text = \"owned\"\n    print(text)\n",
        )
        .expect("frontend verificado");
        let frontend = module.frontend.as_ref().expect("frontend tipado");
        let mut resources =
            crate::resource_ir::lower_and_verify(frontend).expect("Resource SSA verificada");
        for function in &mut resources.source.functions {
            function.expressions.clear();
        }
        let drop_plans = crate::drop_glue::build_module_drop_plans(
            &resources.source,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .expect("layouts verificados");
        let assembly = generate_with_resources(&module, &resources, &drop_plans, false)
            .expect("dispatch desde instrucciones Resource low-level");
        assert!(assembly.contains(".type lg_map_i64_init"), "{assembly}");
        assert!(assembly.contains(".type lg_string_drop"), "{assembly}");
    }

    #[test]
    fn asm_resource_generation_uses_low_level_value_metadata_without_frontend_expressions() {
        let module =
            lower_verified_source("fn main():\n    value = \"verified\"\n    print(value)\n")
                .expect("frontend verificado");
        let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
            .expect("bundle Resource verificado");
        let low_level = backend
            .source()
            .resource_low_level
            .as_ref()
            .expect("Resource low-level")
            .clone();
        let expected = crate::asm_string_codegen::generate(&low_level, backend.drop_plans())
            .expect("ASM generado desde metadata Resource");

        let mut detached_source = low_level;
        detached_source.source = crate::verified_ir::FrontendModule::default();
        let actual = crate::asm_string_codegen::generate(&detached_source, backend.drop_plans())
            .expect("ASM no consulta el frontend");
        assert_eq!(actual, expected);
    }

    #[test]
    fn owned_string_from_i64_executes_equivalently_in_c_and_asm() {
        let source = r#"
fn longitud(s: String) -> Int:
    return s.len()

fn main():
    texto = "prestamo de lectura"
    n = longitud(texto)
    print(to_string(n))
    print(to_string(n > 0))
    print(texto)
"#;
        let module = lower_verified_source(source).expect("frontend verificado");
        let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
            .expect("bundle verificado");
        let assembly = generate_from_verified_backend(&backend).expect("lowering ASM nativo");
        let c_source = crate::codegen::generate_from_verified_backend(&backend)
            .expect("generación C desde bundle verificado");

        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "vega_asm_to_string_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).expect("crear directorio temporal");
        let result = (|| -> Result<(), String> {
            let assembly_path = directory.join("generated.s");
            let c_path = directory.join("generated.c");
            let accounting_path = directory.join("accounting.c");
            let asm_executable = directory.join("generated_asm");
            let c_executable = directory.join("generated_c");
            std::fs::write(&assembly_path, assembly).map_err(|error| error.to_string())?;
            std::fs::write(&c_path, c_source).map_err(|error| error.to_string())?;
            std::fs::write(
                &accounting_path,
                r#"
#include <stddef.h>
#include <stdlib.h>
extern void *__real_malloc(size_t);
extern void __real_free(void *);
static size_t allocations;
static size_t frees;
void *__wrap_malloc(size_t size) {
    void *value = __real_malloc(size);
    if (value) allocations++;
    return value;
}
void __wrap_free(void *value) {
    if (value) frees++;
    __real_free(value);
}
__attribute__((destructor)) static void verify_memory_balance(void) {
    if (allocations != frees) _Exit(93);
}
"#,
            )
            .map_err(|error| error.to_string())?;
            for (source_path, executable, language) in [
                (&assembly_path, &asm_executable, "ASM"),
                (&c_path, &c_executable, "C"),
            ] {
                let mut command = Command::new("cc");
                if language == "C" {
                    command.args(["-std=gnu11"]);
                }
                let compiled = command
                    .args(["-Wl,--wrap=malloc", "-Wl,--wrap=free"])
                    .arg("-o")
                    .arg(executable)
                    .arg(source_path)
                    .arg(&accounting_path)
                    .output()
                    .map_err(|error| error.to_string())?;
                if !compiled.status.success() {
                    return Err(format!(
                        "{language} no compiló:\n{}",
                        String::from_utf8_lossy(&compiled.stderr)
                    ));
                }
            }
            let run_asm = Command::new(&asm_executable)
                .output()
                .map_err(|error| error.to_string())?;
            let run_c = Command::new(&c_executable)
                .output()
                .map_err(|error| error.to_string())?;
            if !run_asm.status.success() || !run_c.status.success() {
                return Err(format!(
                    "ejecución fallida: ASM={} C={}",
                    run_asm.status, run_c.status
                ));
            }
            if run_asm.stdout != run_c.stdout
                || run_asm.stdout != b"19\ntrue\nprestamo de lectura\n"
            {
                return Err(format!(
                    "salida inesperada: C={:?}, ASM={:?}",
                    run_c.stdout, run_asm.stdout
                ));
            }
            Ok(())
        })();
        let cleanup = std::fs::remove_dir_all(&directory).map_err(|error| error.to_string());
        match (result, cleanup) {
            (Ok(()), Ok(())) => {}
            (Err(error), Ok(())) => panic!("{error}"),
            (Ok(()), Err(error)) => panic!("no se pudo limpiar {}: {error}", directory.display()),
            (Err(error), Err(cleanup_error)) => panic!(
                "{error}; además, no se pudo limpiar {}: {cleanup_error}",
                directory.display()
            ),
        }
    }

    #[test]
    fn option_result_negative_branches_execute_equivalently_in_c_and_asm() {
        let source = include_str!("../tests/seguridad/positivos/option_result.lang");
        let module = lower_verified_source(source).expect("fixture frontend verificado");
        let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
            .expect("fixture Resource verificado");
        let assembly = generate_from_verified_backend(&backend).expect("ASM nativo generado");
        let c_source = crate::codegen::generate_from_verified_backend(&backend)
            .expect("C generado desde Resource verificada");

        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "vega_option_result_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).expect("directorio temporal");
        let assembly_path = directory.join("fixture.s");
        let c_path = directory.join("fixture.c");
        let asm_executable = directory.join("fixture_asm");
        let c_executable = directory.join("fixture_c");
        std::fs::write(&assembly_path, assembly).expect("escribir ASM");
        std::fs::write(&c_path, c_source).expect("escribir C");
        for (path, executable, c_backend) in [
            (&assembly_path, &asm_executable, false),
            (&c_path, &c_executable, true),
        ] {
            let mut command = Command::new("cc");
            if c_backend {
                command.args(["-std=gnu11"]);
            }
            let compiled = command
                .arg("-o")
                .arg(executable)
                .arg(path)
                .output()
                .unwrap();
            assert!(
                compiled.status.success(),
                "{} compile failed: {}",
                if c_backend { "C" } else { "ASM" },
                String::from_utf8_lossy(&compiled.stderr)
            );
        }
        let run_asm = Command::new(&asm_executable)
            .output()
            .expect("ejecutar ASM");
        let run_c = Command::new(&c_executable).output().expect("ejecutar C");
        let expected = b"8\n9\npredicados positivos\npredicados negativos\n7\noption ausente\noption propagado\n42\nerror de conversion\n42\nerror propagado\n";
        assert!(run_asm.status.success(), "ASM: {:?}", run_asm);
        assert!(run_c.status.success(), "C: {:?}", run_c);
        assert_eq!(run_asm.stdout, expected);
        assert_eq!(run_c.stdout, expected);
        assert_eq!(run_asm.stdout, run_c.stdout);
        std::fs::remove_dir_all(directory).expect("limpiar directorio temporal");
    }

    fn assert_owner_fixture_parity(source: &str, expected: &[u8], label: &str) {
        let module = lower_verified_source(source).expect("fixture frontend verificado");
        let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
            .expect("fixture Resource verificado");
        let assembly = generate_from_verified_backend(&backend).expect("ASM nativo generado");
        let c_source = crate::codegen::generate_from_verified_backend(&backend)
            .expect("C generado desde Resource verificada");
        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "vega_owner_parity_{}_{}_{}",
            label,
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).expect("directorio temporal");
        let assembly_path = directory.join("fixture.s");
        let c_path = directory.join("fixture.c");
        let asm_executable = directory.join("fixture_asm");
        let c_executable = directory.join("fixture_c");
        std::fs::write(&assembly_path, assembly).expect("escribir ASM");
        std::fs::write(&c_path, c_source).expect("escribir C");
        for (path, executable, c_backend) in [
            (&assembly_path, &asm_executable, false),
            (&c_path, &c_executable, true),
        ] {
            let mut command = Command::new("cc");
            if c_backend {
                command.args(["-std=gnu11"]);
            }
            let compiled = command
                .arg("-o")
                .arg(executable)
                .arg(path)
                .output()
                .unwrap();
            assert!(
                compiled.status.success(),
                "{} compile failed: {}",
                if c_backend { "C" } else { "ASM" },
                String::from_utf8_lossy(&compiled.stderr)
            );
        }
        let run_asm = Command::new(&asm_executable)
            .output()
            .expect("ejecutar ASM");
        let run_c = Command::new(&c_executable).output().expect("ejecutar C");
        assert!(run_asm.status.success(), "ASM: {:?}", run_asm);
        assert!(run_c.status.success(), "C: {:?}", run_c);
        assert_eq!(run_asm.stdout, expected);
        assert_eq!(run_c.stdout, expected);
        assert_eq!(run_asm.stdout, run_c.stdout);
        std::fs::remove_dir_all(directory).expect("limpiar directorio temporal");
    }

    #[test]
    fn list_of_nested_owner_structs_has_c_asm_parity() {
        assert_owner_fixture_parity(
            include_str!("../tests/seguridad/positivos/destruccion_caminos.lang"),
            include_bytes!("../tests/seguridad/positivos/destruccion_caminos.expected"),
            "list_envelope",
        );
    }

    #[test]
    fn specialized_generic_struct_and_resizing_string_map_have_c_asm_parity() {
        assert_owner_fixture_parity(
            include_str!("../tests/seguridad/positivos/estres_colecciones.lang"),
            include_bytes!("../tests/seguridad/positivos/estres_colecciones.expected"),
            "caja_int",
        );
    }

    #[test]
    fn asm_rejects_unimplemented_to_string_before_emitting_code() {
        let module = lower_verified_source("fn main():\n    print(to_string(1.5))\n")
            .expect("frontend verificado");
        let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
            .expect("bundle verificado");
        let error = generate_from_verified_backend(&backend)
            .expect_err("to_string Bool carece de lowering ASM");
        assert!(
            error.iter().any(|message| {
                message.contains("to_string solo tiene lowering verificado para Int y Bool")
            }),
            "{error:#?}"
        );
    }

    fn lower_verified_source(source: &str) -> Result<crate::verified_ir::Module, Vec<String>> {
        let tokens = Lexer::new(source)
            .tokenize()
            .map_err(|error| vec![error.to_string()])?;
        let program = Parser::new(tokens)
            .parse_program()
            .map_err(|error| vec![error.to_string()])?;
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        if !type_errors.is_empty() {
            return Err(type_errors.iter().map(ToString::to_string).collect());
        }
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        if !ownership_errors.is_empty() {
            return Err(ownership_errors
                .into_iter()
                .map(|error| error.msg)
                .collect());
        }
        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts).map_err(
            |errors| {
                errors
                    .into_iter()
                    .map(|error| error.message)
                    .collect::<Vec<_>>()
            },
        )?;
        crate::verified_ir::verify(&module).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
        })?;
        Ok(module)
    }

    #[test]
    fn emits_from_verified_cfg_operations_and_block_terminators() {
        let source = "fn inc(x: Int) -> Int:\n    return x + 1\n\nfn main() -> Int:\n    var total = 0\n    var i = 0\n    while i < 4:\n        i = i + 1\n        if i == 2:\n            continue\n        total = total + inc(i)\n    print(total)\n    return 0\n";
        let module = lower_verified_source(source).unwrap();
        let frontend = module.frontend.as_ref().expect("frontend module");
        assert!(frontend.functions.iter().any(|function| {
            function.ownership_cfg.blocks.iter().any(|block| {
                block.operations().any(|operation| {
                    matches!(
                        operation,
                        crate::ownership_cfg::OwnershipOperation::AssignLocal { .. }
                    )
                })
            })
        }));
        let low_level = crate::verified_ir::lower_scalar_frontend(&module).unwrap();
        assert!(!low_level.functions.is_empty());
        assert!(low_level.functions.iter().any(|function| {
            function.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        instruction.kind,
                        crate::verified_ir::InstructionKind::Print { .. }
                    )
                })
            })
        }));
        let assembly =
            generate_verified_with_drop_plans(&module, &std::collections::BTreeMap::new()).unwrap();
        assert!(assembly.contains(".globl main"));
        assert!(assembly.contains("addq %rcx, %rax"));
        assert!(assembly.contains("call vega_inc"));
        assert!(assembly.contains("call printf@PLT"));
        assert!(assembly.contains("jne .Lvega_"));
        assert!(assembly.contains(".note.GNU-stack"));
    }

    #[test]
    fn emits_assembly_from_the_common_verified_ssa_ir() {
        let source = "fn add(a: Int, b: Int) -> Int:\n    return a + b\n\nfn main() -> Int:\n    print(add(19, 23))\n    return 0\n";
        let module = lower_verified_source(source).unwrap();
        let assembly =
            generate_verified_with_drop_plans(&module, &std::collections::BTreeMap::new()).unwrap();
        assert!(assembly.contains(".globl main"));
        assert!(assembly.contains("addq %rcx, %rax"));
        assert!(assembly.contains("call vega_add"));
        assert!(assembly.contains("call printf@PLT"));
        assert!(assembly.contains(".note.GNU-stack"));
    }

    #[test]
    fn emits_string_from_verified_resource_ssa() {
        let source = "fn main():\n    print(\"String ASM\")\n";
        let module = lower_verified_source(source).unwrap();
        let assembly =
            generate_verified_with_drop_plans(&module, &std::collections::BTreeMap::new()).unwrap();
        assert!(
            assembly.contains("call fwrite@PLT"),
            "ASM debe imprimir String desde su representación nativa"
        );
    }

    #[test]
    fn emits_and_runs_map_operations_from_verified_resource_ssa() {
        let source = r#"
fn build() -> Map[Int, Int]:
    var values: Map[Int, Int] = {}
    values.insert(1, 10)
    values.insert(2, 20)
    values.insert(3, 30)
    values.insert(4, 40)
    values.insert(5, 50)
    values.insert(6, 60)
    values.insert(7, 70)
    values.insert(8, 80)
    values.insert(9, 90)
    return values

fn size(values: Map[Int, Int]) -> Int:
    return values.len()

fn consume(values: own Map[Int, Int]) -> Int:
    return values.len()

fn main():
    var values: Map[Int, Int] = build()
    print(size(values))
    values.insert(1, 11)
    found = values.get(1)
    print(values.len())
    print(values.contains_key(2))
    print(found.unwrap())
    removed = values.remove(2)
    print(removed.unwrap())
    print(values.contains_key(2))
    values.clear()
    print(values.is_empty())
    print(consume(values))
"#;
        let module = lower_verified_source(source).unwrap();
        let resources = crate::resource_ir::lower_and_verify(
            module.frontend.as_ref().expect("verified frontend"),
        )
        .unwrap();
        let drop_plans = crate::drop_glue::build_module_drop_plans(
            module.frontend.as_ref().expect("verified frontend"),
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap();
        let assembly = generate_verified_with_resources(&module, &resources, &drop_plans).unwrap();
        let c_source = crate::codegen::generate_verified(&module, &drop_plans).unwrap();
        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "vega_asm_map_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let result = (|| -> Result<(), String> {
            let assembly_path = directory.join("generated.s");
            let c_path = directory.join("generated.c");
            let asm_executable = directory.join("generated_asm");
            let c_executable = directory.join("generated_c");
            std::fs::write(&assembly_path, assembly).map_err(|error| error.to_string())?;
            std::fs::write(&c_path, c_source).map_err(|error| error.to_string())?;
            let compile_asm = Command::new("cc")
                .args(["-fsanitize=address,undefined"])
                .arg("-o")
                .arg(&asm_executable)
                .arg(&assembly_path)
                .output()
                .map_err(|error| error.to_string())?;
            if !compile_asm.status.success() {
                return Err(format!(
                    "ASM Map no compiló:\n{}",
                    String::from_utf8_lossy(&compile_asm.stderr)
                ));
            }
            let compile_c = Command::new("cc")
                .args(["-std=gnu11", "-fsanitize=address,undefined", "-o"])
                .arg(&c_executable)
                .arg(&c_path)
                .output()
                .map_err(|error| error.to_string())?;
            if !compile_c.status.success() {
                return Err(format!(
                    "C Map no compiló:\n{}",
                    String::from_utf8_lossy(&compile_c.stderr)
                ));
            }
            let run_asm = Command::new(&asm_executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| error.to_string())?;
            if !run_asm.status.success() {
                return Err(format!(
                    "ASM Map falló (stdout {:?}):\n{}",
                    String::from_utf8_lossy(&run_asm.stdout),
                    String::from_utf8_lossy(&run_asm.stderr)
                ));
            }
            let run_c = Command::new(&c_executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| error.to_string())?;
            if !run_c.status.success() {
                return Err(format!(
                    "C Map falló (stdout {:?}):\n{}",
                    String::from_utf8_lossy(&run_c.stdout),
                    String::from_utf8_lossy(&run_c.stderr)
                ));
            }
            if run_asm.stdout != run_c.stdout {
                return Err(format!(
                    "salidas C/ASM Map distintas: C={:?}, ASM={:?}",
                    run_c.stdout, run_asm.stdout
                ));
            }
            if run_asm.stdout != b"9\n9\ntrue\n11\n20\nfalse\ntrue\n0\n" {
                return Err(format!("salida ASM Map inesperada: {:?}", run_asm.stdout));
            }
            Ok(())
        })();
        let cleanup = std::fs::remove_dir_all(&directory).map_err(|error| error.to_string());
        match (result, cleanup) {
            (Ok(()), Ok(())) => {}
            (Err(error), Ok(())) => panic!("{error}"),
            (Ok(()), Err(error)) => panic!("no se pudo limpiar {}: {error}", directory.display()),
            (Err(error), Err(cleanup_error)) => {
                panic!(
                    "{error}; además, no se pudo limpiar {}: {cleanup_error}",
                    directory.display()
                )
            }
        }
    }

    #[test]
    fn emits_owned_map_keys_and_values_in_insertion_order() {
        let source = r#"
fn main():
    var empty: Map[Int, Int] = {}
    empty_keys = empty.keys()
    empty_values = empty.values()
    print(empty_keys.len())
    print(empty_values.len())
    var source: Map[Int, Int] = {}
    source.insert(30, 300)
    source.insert(10, 100)
    source.insert(20, 200)
    source.insert(40, 400)
    source.insert(50, 500)
    source.insert(60, 600)
    source.insert(70, 700)
    source.insert(80, 800)
    source.insert(90, 900)
    source.insert(30, 301)
    removed = source.remove(10)
    source.insert(10, 101)
    keys = source.keys()
    values = source.values()
    print(keys[0])
    print(keys[1])
    print(keys[2])
    print(keys[3])
    print(keys[4])
    print(keys[5])
    print(keys[6])
    print(keys[7])
    print(keys[8])
    print(values[0])
    print(values[1])
    print(values[2])
    print(values[3])
    print(values[4])
    print(values[5])
    print(values[6])
    print(values[7])
    print(values[8])
    source.clear()
    source.clear()
    print(source.is_empty())
"#;
        let module = lower_verified_source(source).unwrap();
        let resources = crate::resource_ir::lower_and_verify(
            module.frontend.as_ref().expect("verified frontend"),
        )
        .unwrap();
        let drop_plans = crate::drop_glue::build_module_drop_plans(
            module.frontend.as_ref().expect("verified frontend"),
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap();
        let assembly = generate_verified_with_resources(&module, &resources, &drop_plans).unwrap();
        let c_source = crate::codegen::generate_verified(&module, &drop_plans).unwrap();
        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "vega_asm_map_projection_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let result = (|| -> Result<(), String> {
            let assembly_path = directory.join("generated.s");
            let c_path = directory.join("generated.c");
            let asm_executable = directory.join("generated_asm");
            let c_executable = directory.join("generated_c");
            std::fs::write(&assembly_path, assembly).map_err(|error| error.to_string())?;
            std::fs::write(&c_path, c_source).map_err(|error| error.to_string())?;
            for (name, source_path, executable, flags) in [
                (
                    "ASM",
                    assembly_path.as_path(),
                    asm_executable.as_path(),
                    vec!["-fsanitize=address,undefined"],
                ),
                (
                    "C",
                    c_path.as_path(),
                    c_executable.as_path(),
                    vec!["-std=gnu11", "-fsanitize=address,undefined"],
                ),
            ] {
                let compile = Command::new("cc")
                    .args(flags)
                    .arg("-o")
                    .arg(executable)
                    .arg(source_path)
                    .output()
                    .map_err(|error| error.to_string())?;
                if !compile.status.success() {
                    return Err(format!(
                        "{name} Map keys/values no compiló:\n{}",
                        String::from_utf8_lossy(&compile.stderr)
                    ));
                }
            }
            let run_asm = Command::new(&asm_executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| error.to_string())?;
            if !run_asm.status.success() {
                return Err(format!(
                    "ASM Map keys/values falló (stdout {:?}):\n{}",
                    String::from_utf8_lossy(&run_asm.stdout),
                    String::from_utf8_lossy(&run_asm.stderr)
                ));
            }
            let run_c = Command::new(&c_executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| error.to_string())?;
            if !run_c.status.success() {
                return Err(format!(
                    "C Map keys/values falló (stdout {:?}):\n{}",
                    String::from_utf8_lossy(&run_c.stdout),
                    String::from_utf8_lossy(&run_c.stderr)
                ));
            }
            if run_asm.stdout != run_c.stdout {
                return Err(format!(
                    "salidas C/ASM Map keys/values distintas: C={:?}, ASM={:?}",
                    run_c.stdout, run_asm.stdout
                ));
            }
            if run_asm.stdout
                != b"0\n0\n30\n20\n40\n50\n60\n70\n80\n90\n10\n301\n200\n400\n500\n600\n700\n800\n900\n101\ntrue\n"
            {
                return Err(format!(
                    "salida ASM Map keys/values inesperada: {:?}",
                    run_asm.stdout
                ));
            }
            Ok(())
        })();
        let cleanup = std::fs::remove_dir_all(&directory).map_err(|error| error.to_string());
        match (result, cleanup) {
            (Ok(()), Ok(())) => {}
            (Err(error), Ok(())) => panic!("{error}"),
            (Ok(()), Err(error)) => panic!("no se pudo limpiar {}: {error}", directory.display()),
            (Err(error), Err(cleanup_error)) => {
                panic!(
                    "{error}; además, no se pudo limpiar {}: {cleanup_error}",
                    directory.display()
                )
            }
        }
    }

    #[test]
    fn emits_owned_and_nested_map_specializations_from_resource_ssa() {
        let source = r#"
fn main():
    var labels: Map[String, List[Int]] = {}
    var first: List[Int] = []
    first.push(7)
    labels.insert("items", first)
    label_keys = labels.keys()
    label_values = labels.values()
    print(label_keys.len())
    print(label_values.len())
    labels.clear()

    var flags: Map[Int, Bool] = {}
    flags.insert(4, true)
    flag_values = flags.values()
    print(flag_values.len())
    removed_flag = flags.remove(4)
    print(removed_flag.unwrap())
    flags.clear()

    var inner: Map[Int, String] = {}
    inner.insert(3, "nested")
    inner_keys = inner.keys()
    print(inner_keys[0])
    print(inner.contains_key(3))
    var nested: Map[Int, Map[Int, String]] = {}
    nested.insert(1, inner)
    nested_keys = nested.keys()
    nested_values = nested.values()
    print(nested_keys[0])
    print(nested_values.len())
    print(nested.contains_key(1))
    found = nested.get(1)
    found_map = found.unwrap()
    print(found_map.len())
    print(found_map.contains_key(3))
    found_keys = found_map.keys()
    print(found_keys[0])
    found_text = found_map.get(3)
    print(found_text.unwrap())
    removed = nested.remove(1)
    var removed_map = removed.unwrap()
    print(removed_map.contains_key(3))
    removed_text = removed_map.get(3)
    print(removed_text.unwrap())
    removed_map.clear()
    nested.clear()
"#;
        let module = lower_verified_source(source).unwrap();
        let resources = crate::resource_ir::lower_and_verify(
            module.frontend.as_ref().expect("verified frontend"),
        )
        .unwrap();
        let drop_plans = crate::drop_glue::build_module_drop_plans(
            module.frontend.as_ref().expect("verified frontend"),
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap();
        let assembly = generate_verified_with_resources(&module, &resources, &drop_plans).unwrap();
        assert!(assembly.contains("lg_map_string_list_i64"));
        assert!(assembly.contains("lg_map_i64_map_i64_string"));
        assert!(
            assembly.contains(".type lg_map_i64_string_init, @function"),
            "falta especialización para Map[Int, String]: {:?}",
            module
                .frontend
                .as_ref()
                .unwrap()
                .functions
                .iter()
                .flat_map(|function| function.locals.iter().map(|local| local.ty.clone()))
                .collect::<Vec<_>>()
        );
        let c_source = crate::codegen::generate_verified(&module, &drop_plans).unwrap();
        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "vega_asm_map_owned_nested_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let result = (|| -> Result<(), String> {
            let assembly_path = directory.join("generated.s");
            let c_path = directory.join("generated.c");
            let asm_executable = directory.join("generated_asm");
            let c_executable = directory.join("generated_c");
            std::fs::write(&assembly_path, assembly).map_err(|error| error.to_string())?;
            std::fs::write(&c_path, c_source).map_err(|error| error.to_string())?;
            for (name, source_path, executable, flags) in [
                (
                    "ASM",
                    assembly_path.as_path(),
                    asm_executable.as_path(),
                    vec!["-fsanitize=address,undefined"],
                ),
                (
                    "C",
                    c_path.as_path(),
                    c_executable.as_path(),
                    vec!["-std=gnu11", "-fsanitize=address,undefined"],
                ),
            ] {
                let compile = Command::new("cc")
                    .args(flags)
                    .arg("-o")
                    .arg(executable)
                    .arg(source_path)
                    .output()
                    .map_err(|error| error.to_string())?;
                if !compile.status.success() {
                    return Err(format!(
                        "{name} owned/nested Map no compiló:\n{}",
                        String::from_utf8_lossy(&compile.stderr)
                    ));
                }
            }
            let run_asm = Command::new(&asm_executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| error.to_string())?;
            if !run_asm.status.success() {
                return Err(format!(
                    "ASM owned/nested Map falló (stdout {:?}):\n{}",
                    String::from_utf8_lossy(&run_asm.stdout),
                    String::from_utf8_lossy(&run_asm.stderr)
                ));
            }
            let run_c = Command::new(&c_executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| error.to_string())?;
            if !run_c.status.success() {
                return Err(format!(
                    "C owned/nested Map falló (stdout {:?}):\n{}",
                    String::from_utf8_lossy(&run_c.stdout),
                    String::from_utf8_lossy(&run_c.stderr)
                ));
            }
            if run_asm.stdout != run_c.stdout {
                return Err(format!(
                    "salidas C/ASM owned/nested Map distintas: C={:?}, ASM={:?}",
                    run_c.stdout, run_asm.stdout
                ));
            }
            if run_asm.stdout
                != b"1\n1\n1\ntrue\n3\ntrue\n1\n1\ntrue\n1\ntrue\n3\nnested\ntrue\nnested\n"
            {
                return Err(format!(
                    "salida ASM owned/nested Map inesperada: {:?}",
                    run_asm.stdout
                ));
            }
            Ok(())
        })();
        let cleanup = std::fs::remove_dir_all(&directory).map_err(|error| error.to_string());
        match (result, cleanup) {
            (Ok(()), Ok(())) => {}
            (Err(error), Ok(())) => panic!("{error}"),
            (Ok(()), Err(error)) => panic!("no se pudo limpiar {}: {error}", directory.display()),
            (Err(error), Err(cleanup_error)) => {
                panic!(
                    "{error}; además, no se pudo limpiar {}: {cleanup_error}",
                    directory.display()
                )
            }
        }
    }

    #[test]
    fn rejects_map_bool_keys_without_falling_back_to_c() {
        let source = r#"
fn main():
    var values: Map[Bool, Int] = {}
"#;
        let module = lower_verified_source(source).unwrap();
        let drop_plans = crate::drop_glue::build_module_drop_plans(
            module.frontend.as_ref().expect("verified frontend"),
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap();
        let errors = generate_verified_with_drop_plans(&module, &drop_plans).unwrap_err();
        assert!(
            errors
                .join("\n")
                .contains("Hash/Eq ASM no está verificado para la clave Bool"),
            "ASM debe rechazar explícitamente Map[Bool, Int] sin fallback: {errors:?}"
        );
    }

    #[test]
    fn rejects_unimplemented_types_in_string_programs_without_fallback() {
        let source = "fn main():\n    print(\"String ASM\")\n    print(1.25)\n";
        let module = lower_verified_source(source).unwrap();
        let errors = generate_verified_with_drop_plans(&module, &std::collections::BTreeMap::new())
            .unwrap_err();
        assert!(
            errors
                .join("\n")
                .contains("Float no tiene lowering ASM String"),
            "el backend debe rechazar Float explícitamente sin fallback: {errors:?}"
        );
    }
}
