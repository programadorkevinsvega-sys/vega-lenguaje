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

## Interoperabilidad C: reglas no negociables

Antes de crear o modificar compatibilidad con C, leer obligatoriamente:
- [docs/REGLAS_FFI_C.md](docs/REGLAS_FFI_C.md), reglas normativas de seguridad y rendimiento.
- [docs/FFI_C_ABI.md](docs/FFI_C_ABI.md), representación y ABI realmente implementados.
- La sección 4.6 y siguientes de [docs/ESPECIFICACION_V0.md](docs/ESPECIFICACION_V0.md).

Obligaciones para todo cambio FFI:
- C es una frontera de confianza; una declaración `extern` no demuestra que el binario cumpla su contrato.
- Nunca debilitar tipos, ownership, préstamos, exclusividad, movimientos, liberación o límites para hacer compatible una biblioteca C.
- Rechazar en compilación las capacidades o combinaciones sin contrato/representación segura. No asumir firmas ni inventar garantías.
- No pasar recursos propietarios como si fueran vistas `read`; `const` en C no demuestra que un puntero no escape. En particular, `read String` requiere una vista ABI sin metadatos de propiedad. Si aún no existe, no declarar esa combinación plenamente segura.
- Todo `mut` debe mantener exclusividad e invariantes; todo `own` debe transferir un único dueño y destructor compatible en todos los caminos.
- No exponer layouts privados del runtime. Usar la cabecera ABI generada y versionar cambios incompatibles.
- El código Vega que no usa FFI no debe pagar costes de FFI. Evitar copias, asignaciones, boxing o despacho innecesarios sin quitar comprobaciones de seguridad.
- Los cambios de rendimiento deben aportar medidas reproducibles; los cambios semánticos/ABI deben incluir pruebas negativas, adaptador C real y ejecución con sanitizadores aplicables.
- No afirmar que sanitizadores o tests prueban que una biblioteca C arbitraria sea segura.
- Si una biblioteca no confiable necesita aislamiento, usar una frontera de proceso; no presentar FFI in-process como sandbox.
- Marcar como pendiente cualquier regla que todavía no esté implementada. No documentar una capacidad futura como existente.

## Entrega

Resume los archivos modificados, los comandos ejecutados y sus resultados. Si no puedes ejecutar una comprobación, indícalo expresamente y no declares CI exitoso.

## Especificación del lenguaje Vega

Antes de modificar el lenguaje, lee obligatoriamente [docs/ESPECIFICACION_V0.md](docs/ESPECIFICACION_V0.md). Es la referencia normativa de las decisiones de diseño de Vega v0: sintaxis, tipos, ownership, préstamos, mutabilidad, errores, traits, genéricos, concurrencia, codegen y runtime.

- No cambies decisiones de diseño de forma implícita ni adaptes la especificación a una limitación accidental del código.
- Distingue siempre entre funcionalidad especificada y funcionalidad realmente implementada.
- Si código, pruebas y especificación discrepan, identifica la discrepancia y resuélvela en todas las capas afectadas; no debilites las garantías para hacer pasar CI.
- Añade pruebas positivas y negativas para cambios semánticos, incluyendo ejecución del C generado cuando corresponda.
- Si se aprueba un cambio de diseño, actualiza la especificación en el mismo conjunto de cambios.
