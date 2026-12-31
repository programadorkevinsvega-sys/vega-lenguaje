use super::imports::{
    is_nominal_struct_type, list_runtime_for, map_i64_projection_runtime, map_i64_runtime,
    map_runtime_for, string_runtime, struct_drop_runtime_for, type_from_layout, BTreeMap, BTreeSet,
    FunctionEmitter, LayoutType,
};
use super::module_plan::{build_module_plan, ResourceModulePlan};
use super::validation::validate_resource_input;

pub(crate) fn generate(
    resources: &crate::resource_ir::ResourceSsaModule,
    low_level: &crate::resource_ir::ResourceLowLevelModule,
    drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Result<String, Vec<String>> {
    crate::verified_backend::verify_resource_bundle(resources, low_level).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| {
                format!(
                    "backend ASM String: IR/OwnerId no verificada en '{}': {}",
                    error.function, error.message
                )
            })
            .collect::<Vec<_>>()
    })?;
    validate_resource_input(resources, drop_plans)?;
    let ResourceModulePlan {
        symbols,
        literals,
        contains_string,
        contains_map,
        runtime_maps,
        runtime_lists,
    } = build_module_plan(resources, drop_plans)?;
    let mut output = String::from(
        "        .section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_i64_raw:\n    .string \"%ld\"\n.Lvega_true:\n    .string \"true\"\n.Lvega_false:\n    .string \"false\"\n.Lvega_alloc_error:\n    .ascii \"panic: fallo al concatenar String\\n\"\n.Lvega_overflow_error:\n    .ascii \"panic: String demasiado grande para concatenar\\n\"\n.Lvega_owner_error:\n    .ascii \"panic: estado de String propietario invalido\\n\"\n.Lvega_map_error:\n            .ascii \"panic: estado o asignacion de Map invalido\\n\"\n.Lvega_map_ids_error:\n    .ascii \"panic: Map element identity leak\\n\"\n.Lvega_option_error:\n    .ascii \"panic: unwrap de Option[Int] sin valor\\n\"\n",
    );
    for literal in literals.values() {
        output.push_str(&format!("{}:\n", literal.label));
        if literal.bytes.is_empty() {
            output.push_str("    .byte 0\n");
        } else {
            for chunk in literal.bytes.chunks(16) {
                output.push_str("    .byte ");
                for (index, byte) in chunk.iter().enumerate() {
                    if index > 0 {
                        output.push_str(", ");
                    }
                    output.push_str(&format!("{byte}"));
                }
                output.push('\n');
            }
            output.push_str("    .byte 0\n");
        }
    }
    if resources.functions.iter().any(|function| {
        function.values.iter().any(|value| {
            matches!(
                &value.kind,
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Method { name, .. },
                    ..
                } if name == "to_int"
            )
        })
    }) {
        output.push_str(".Lvega_parse_error:\n    .string \"texto no es un entero valido\"\n");
    }
    output.push_str(".text\n");

    for (index, function) in resources.functions.iter().enumerate() {
        let mut emitter = FunctionEmitter::new(
            function,
            function,
            &resources.functions,
            drop_plans,
            &symbols,
            &literals,
            index,
        )
        .map_err(|error| vec![error])?;
        output.push_str(&emitter.emit().map_err(|error| vec![error])?);
    }
    if contains_string {
        output.push_str(string_runtime());
    }
    let mut runtime_structs = BTreeSet::new();
    for plan in drop_plans.values() {
        for (layout, body) in &plan.functions {
            if matches!(body, crate::drop_glue::DropGlueBody::Struct { .. }) {
                if let Some(ty) = type_from_layout(layout).filter(is_nominal_struct_type) {
                    runtime_structs.insert(ty);
                }
            }
        }
    }
    for ty in runtime_structs {
        if let Some(runtime) = struct_drop_runtime_for(&ty, drop_plans) {
            output.push_str(&runtime);
        }
    }
    if contains_map || !runtime_lists.is_empty() {
        output.push_str(map_i64_runtime());
        output.push_str(map_i64_projection_runtime());
    }
    for list_type in &runtime_lists {
        if let Some(runtime) = list_runtime_for(list_type, drop_plans) {
            output.push_str(&runtime);
        }
    }
    for map_type in &runtime_maps {
        if let Some(runtime) = map_runtime_for(map_type, drop_plans) {
            output.push_str(&runtime);
        }
    }
    output.push_str(
        r#"
.Lvega_string_alloc_failure:
    movq $2, %rdi
    leaq .Lvega_alloc_error(%rip), %rsi
    movq $34, %rdx
    jmp .Lvega_string_exit
.Lvega_string_overflow:
    movq $2, %rdi
    leaq .Lvega_overflow_error(%rip), %rsi
    movq $47, %rdx
    jmp .Lvega_string_exit
.Lvega_string_invalid_owner:
.Lvega_string_runtime_failure:
    movq $2, %rdi
    leaq .Lvega_owner_error(%rip), %rsi
    movq $44, %rdx
    jmp .Lvega_string_exit
.Lvega_map_runtime_failure:
    movq $2, %rdi
    leaq .Lvega_map_error(%rip), %rsi
    movq $43, %rdx
    jmp .Lvega_string_exit
.Lvega_map_ids_mismatch:
    movq $2, %rdi
    leaq .Lvega_map_ids_error(%rip), %rsi
    movq $33, %rdx
    jmp .Lvega_string_exit
.Lvega_option_unwrap_failure:
    movq $2, %rdi
    leaq .Lvega_option_error(%rip), %rsi
    movq $39, %rdx
.Lvega_string_exit:
    call write@PLT
    movq $101, %rdi
    call exit@PLT
.Lvega_integer_overflow:
    ud2
.section .note.GNU-stack,"",@progbits
"#,
    );
    Ok(output)
}
