# Instrucciones para agentes de código

## Calidad obligatoria para cambios Rust

Antes de considerar terminado cualquier cambio en Rust:

1. Ejecuta `cargo fmt --all` para aplicar el formato.
2. Ejecuta `cargo fmt --all -- --check` para verificarlo.
3. Ejecuta `cargo check --all-targets`.
4. Ejecuta `cargo clippy --all-targets --all-features -- -D warnings`.
5. Ejecuta `cargo build --verbose`.

Todos los comandos deben terminar correctamente. No afirmes que una comprobación pasó si no se ejecutó y no se observó su resultado.

## Cómo resolver avisos de Clippy

- Corrige la causa del aviso, no lo ocultes.
- No agregues `#[allow(...)]`, no reduzcas el nivel de lint y no elimines `-D warnings` para hacer pasar CI.
- Conserva la semántica y el comportamiento del programa; evita refactorizaciones ajenas al aviso.
- Usa las sugerencias de Clippy solo cuando sean equivalentes en comportamiento y compatibles con la versión de Rust del proyecto.
- Si una sugerencia puede cambiar el comportamiento, explica el riesgo y no la apliques sin verificarla.
- Después de corregir avisos, vuelve a ejecutar toda la secuencia de calidad, no solo Clippy.

## Entrega

Resume los archivos modificados, los comandos ejecutados y sus resultados. Si no puedes ejecutar una comprobación, indícalo expresamente y no declares CI exitoso.
