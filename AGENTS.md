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

## Certificación integral de seguridad

Antes de modificar ownership, typeck, codegen, runtime, APIs externas, fuzzing o concurrencia, leer también [docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md](docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md). Sus siete frentes y la pasada única de CI son criterios obligatorios de aceptación; no se debe marcar un frente como completado solo por documentarlo o probarlo de forma aislada.

Los contratos externos se declaran en `contracts/externals.vgc`. Antes de añadir o cambiar llamadas externas, revisar ese manifiesto y `src/contracts.rs`; no introducir whitelists por nombre ni asumir modos. Todo contrato debe declarar firma tipada completa, modos de parámetros y receptor, y `from` cuando retorne una vista.

## Especificación del lenguaje Vega

Antes de modificar el lenguaje, lee obligatoriamente [docs/ESPECIFICACION_V0.md](docs/ESPECIFICACION_V0.md). Es la referencia normativa de las decisiones de diseño de Vega v0: sintaxis, tipos, ownership, préstamos, mutabilidad, errores, traits, genéricos, concurrencia, codegen y runtime.

- No cambies decisiones de diseño de forma implícita ni adaptes la especificación a una limitación accidental del código.
- Distingue siempre entre funcionalidad especificada y funcionalidad realmente implementada.
- Si código, pruebas y especificación discrepan, identifica la discrepancia y resuélvela en todas las capas afectadas; no debilites las garantías para hacer pasar CI.
- Añade pruebas positivas y negativas para cambios semánticos, incluyendo ejecución del C generado cuando corresponda.
- Si se aprueba un cambio de diseño, actualiza la especificación en el mismo conjunto de cambios.
