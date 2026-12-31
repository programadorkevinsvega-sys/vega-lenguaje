use super::*;

/// Emite una cabecera C autocontenida para los adaptadores nativos del ABI FFI.
/// Incluye los tipos exactos que el backend genera y solo las declaraciones
/// externas (no los prototipos estáticos de las funciones Vega).
pub(crate) fn generate_ffi_header(program: &Program) -> Result<String, Vec<CodegenError>> {
    let mut g = Gen::new();
    g.run(program);
    g.errors
        .retain(|e| !(e.func == "main" && e.msg == "no hay una función `main`"));
    if !g.errors.is_empty() {
        return Err(g.errors);
    }

    let mut header = String::new();
    header.push_str("/* Cabecera generada por Vega. No editar a mano. */\n");
    header.push_str("#ifndef VEGA_GENERATED_FFI_H\n#define VEGA_GENERATED_FFI_H\n#define VEGA_FFI_ABI_VERSION 2\n");
    header.push_str(RUNTIME);
    header.push('\n');
    header.push_str(&g.type_defs);
    header.push_str("\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n");
    header.push_str(&g.ffi_protos);
    header.push_str("#ifdef __cplusplus\n}\n#endif\n#endif /* VEGA_GENERATED_FFI_H */\n");
    Ok(header)
}
