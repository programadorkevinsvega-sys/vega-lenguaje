use super::*;

#[test]
fn fs_se_traduce_a_funciones_del_runtime() {
    let src = "import fs\n\nfn main() -> Result[Unit, Error]:\n    t = fs.read_to_string(\"a.txt\")?\n    print(t)\n    return Ok(unit)\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_fs_read_to_string("), "{}", c);
    assert!(c.contains("lg_Result_Str_Error"), "{}", c);
}

#[test]
fn archivos_se_leen_y_escriben_sin_fugas() {
    let src = include_str!("../../../../../ejemplos/archivos.lang");
    if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "archivos", true) {
        assert!(ok, "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
        assert_eq!(stdout, "hola desde el lenguaje\ntrue\nerror esperado\n");
    }
}

#[test]
fn ffi_emite_abi_tipos_opacos_metodos_y_destructores() {
    let src = include_str!("../../../../../tests/seguridad/ffi/main.lang");
    let c = genera(src).expect("codegen FFI");
    assert!(
        c.contains("typedef struct lg_store_Buffer { void *ptr; } lg_store_Buffer"),
        "{}",
        c
    );
    assert!(
        c.contains("extern void vega_store_Buffer_drop(void *)"),
        "{}",
        c
    );
    assert!(c.contains("vega_store_Buffer_read"), "{}", c);
    assert!(c.contains("vega_store_Buffer_bump"), "{}", c);
    assert!(c.contains("lg_drop_store_Buffer"), "{}", c);
    assert!(c.contains("d_handle = false"), "{}", c);
    assert!(!c.contains("lg_clone_store_Buffer"), "{}", c);

    let header = generate_ffi_header(&parse(src)).expect("cabecera FFI");
    assert!(
        header.contains("#define VEGA_FFI_ABI_VERSION 2"),
        "{}",
        header
    );
    assert!(
        header
            .contains("typedef struct lg_str_view { const char *ptr; int64_t len; } lg_str_view;"),
        "{}",
        header
    );
    assert!(
        header.contains("extern int64_t vega_store_view_len(const lg_str_view a0_value);"),
        "{}",
        header
    );
    assert!(header.contains("lg_store_Row"), "{}", header);
    assert!(header.contains("vega_store_create"), "{}", header);
    assert!(header.contains("vega_store_identity__Int"), "{}", header);
    assert!(header.contains("vega_store_Buffer_drop"), "{}", header);
    assert!(c.contains("((lg_str_view){ .ptr ="), "{}", c);
}

#[test]
fn ffi_rechaza_prestamo_de_registro_con_recursos() {
    let src = "import store\n\nextern store:\n    type Row:\n        name: String\n    fn inspect(value: store.Row) -> Int\n\nfn main():\n    print(\"no debe llegar\")\n";
    let errors = genera(src).expect_err("read de registro propietario debe rechazarse");
    assert!(
        errors
            .iter()
            .any(|e| e.msg.contains("vista ABI no propietaria")),
        "{:?}",
        errors
    );
}

#[test]
fn ffi_rechaza_prestamo_mutable_de_registro_con_recursos() {
    let src = "import store\n\nextern store:\n    type Row:\n        name: String\n    fn modify(value: mut store.Row) -> Unit\n\nfn main():\n    print(\"no debe llegar\")\n";
    let errors = genera(src).expect_err("mut de registro propietario debe rechazarse");
    assert!(
        errors
            .iter()
            .any(|e| e.msg.contains("vista ABI no propietaria")),
        "{:?}",
        errors
    );
}

#[test]
fn ffi_rechaza_prestamo_mutable_de_string_propietario() {
    let src = "import store\n\nextern store:\n    fn mutate(value: mut String) -> Unit\n\nfn main():\n    print(\"no debe llegar\")\n";
    let errors = genera(src).expect_err("mut String debe rechazarse hasta tener vista mutable");
    assert!(
        errors
            .iter()
            .any(|e| e.msg.contains("vista ABI no propietaria")),
        "{:?}",
        errors
    );
}

#[test]
fn los_handles_ffi_no_admiten_clonacion() {
    let src = "import store\n\nextern store:\n    type Buffer\n    fn create() -> store.Buffer\n\nfn main():\n    a = store.create()\n    b = a.clone()\n    print(\"no debe llegar\")\n";
    let errors = genera(src).expect_err("handle FFI no clonable");
    assert!(
        errors
            .iter()
            .any(|e| e.msg.contains("recursos no clonables")),
        "{:?}",
        errors
    );
}

#[test]
fn hola_compila_y_se_ejecuta_si_hay_cc() {
    let src = include_str!("../../../../../ejemplos/hola.lang");
    let (stdout, _stderr, ok) = match construye_y_ejecuta(src, "hola", false) {
        Some(r) => r,
        None => return,
    };
    assert!(ok);
    let esperado = "punto: 3, 4\narea: 15\nfib(0) = 0\nfib(1) = 1\nfib(2) = 1\nfib(3) = 2\nfib(4) = 3\nok 6\nerror: división por cero\n";
    assert_eq!(stdout, esperado);
}

#[test]
fn hola_no_tiene_fugas_ni_errores_de_memoria() {
    let src = include_str!("../../../../../ejemplos/hola.lang");
    if let Some((_, stderr, ok)) = construye_y_ejecuta(src, "hola_asan", true) {
        assert!(ok, "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
    }
}

#[test]
fn c_backend_rejects_string_program_outside_resource_subset_without_ast_fallback() {
    let source = r#"
struct Wrapper[T]:
    text: T

fn main():
    print("Resource SSA only")
"#;
    let program = parse(source);
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
        .unwrap_or_else(|errors| panic!("verified IR: {errors:#?}"));
    let frontend = &module;
    let resources = crate::resource_ir::lower_and_verify(frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let plans = crate::drop_glue::build_module_drop_plans(
        frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("Drop plans: {errors:#?}"));

    assert!(
        resources
            .functions
            .iter()
            .any(|function| function.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        instruction,
                        crate::resource_ir::ResourceInstruction { kind: crate::resource_ir::ResourceInstructionKind::AllocateString { .. }, .. }
                    )
                })
            })),
        "fixture debe contener AllocateString canónico"
    );
    assert!(
        crate::resource_c_codegen::support_error(&resources).is_some(),
        "las declaraciones genéricas deben permanecer fuera del subconjunto implementado"
    );
    let direct_error = crate::resource_c_codegen::generate(&resources, &low_level)
        .expect_err("el emisor directo también debe rechazar módulos no soportados");
    assert!(
        direct_error.message.contains("sin lowering C completo"),
        "el emisor directo no debe permitir saltarse supports: {direct_error:#?}"
    );

    let errors = generate_verified_with_resources(&resources, &low_level, &plans)
        .expect_err("un módulo no soportado debe rechazarse, nunca compilarse desde AST");
    assert!(
        errors
            .iter()
            .any(|error| error.msg.contains("sin fallback al AST")),
        "rechazo explícito requerido: {errors:#?}"
    );
}
