Objetivo: Completar la Fase 1 de `completar_tipos.md`: String desde Resource SSA en C y ASM nativo, con propiedad segura, destrucción determinista y sin fallback.
Rama: `feature/phase-1-1-owner-model-completion`; baseline: `75c5861`.
Entrega: `ask-on-risk`; checks: Cargo quality, fixture diferencial C/ASM con ASan/UBSan y contabilidad, runtime de fallo de asignación. El runner general actualmente se detiene después en un fixture `Map` fuera de Fase 1.

## Specs

### S1 — Resource SSA y backend C

> "Resource SSA
> - Completar asignación de literales y concatenación de String.
> - Conservar OwnerId durante movimientos y transferencias.
> - Completar MoveOwner, AssignOwner y DropOwner.
> - Conectar temporales, locales, parámetros own y retornos entre funciones.
> - Resolver los estados de propietarios en ramas, bucles y retornos.
> - Garantizar destrucción exactamente una vez.
> Backend C
> - Terminar el generador directo desde Resource SSA.
> - Integrar el runtime lg_str.
> - Completar asignación, reemplazo, movimiento y destrucción.
> - Resolver préstamos read y las vistas str.
> - Eliminar las rutas incompletas que aceptan operaciones sin representarlas."

Conservar el gate de frontend y Resource SSA verificada. El emisor C de producción no debe recibir AST ni recurrir al generador histórico. No debilitar tipos, préstamos, ownership, errores ni destructores.

### S2 — Backend ASM nativo

> "Backend ASM
> - Implementar representación física de String.
> - ABI de parámetros y retornos propietarios.
> - Transferencias entre funciones.
> - Reserva y liberación de memoria.
> - Drop glue nativo.
> - Gestión de errores de asignación."

Implementar el subconjunto requerido directamente en GNU AT&T x86-64 Linux/System V desde entradas verificadas. No traducir a C, llamar al backend C como paso oculto ni reconstruir ownership desde AST. Cualquier construcción sin lowering nativo completo sigue siendo rechazada.

### S3 — Certificación de Fase 1

> "Certificación: cadenas vacías, UTF-8, concatenación, movimientos, retornos, parámetros, reasignaciones, ramas, bucles y fallos de asignación. Comparación C/ASM con ASan, UBSan y contabilidad de memoria.
>
> Criterio de salida: String funciona realmente en ambos backends."

Añadir pruebas Vega positivas y negativas por la interfaz pública; ejecutar C y ASM sobre los mismos casos compatibles, comparar salida y código de salida, e instrumentar asignaciones, transferencias y destrucciones. Incluir el camino de fallo de asignación; los límites no soportados deben seguir fallando explícitamente.

## Tasks

- T1 — S1-S3: Completar String Resource SSA C/ASM, ABI, runtime nativo, pruebas de regresión y documentación; route: inline; status: done; risk: item 2 (ownership, préstamos y destrucción de memoria); commit: `d350615`.
- T2 — S2-S3: Actualizar la comprobación de CI que todavía espera el rechazo de String en ASM; route: inline; status: done; risk: item 5 (CI/delivery); commit: `18b34d0`.

## Log

- L1 (2026-12-12): "termina lo de String tal cual como dice la fase 1"
- L2 (2026-12-12): Auditoría inicial: C Resource SSA String pasó su fixture ASan/UBSan con 3 asignaciones, 3 liberaciones y saldo 0. ASM todavía rechaza String por falta de lowering nativo de OwnerId; no existe comparación C/ASM de String. El runner general se detiene después en un fixture que contiene `Map`, fuera del alcance de esta fase.
- L3 (2026-12-12): Se leyó `docs/ESPECIFICACION_V0.md`, `docs/IR_VEGA_V0.md`, `docs/BACKENDS_C_ASM.md` y `docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md` antes de implementar. ASM debe seguir en x86-64 Linux/System V/GNU AT&T, consumir decisiones verificadas y rechazar cualquier construcción aún sin lowering.
- L4 (2026-12-12): El fixture ampliado con `repeated = repeated + "x"` dentro de un bucle expuso que C liberaba el String anterior antes de evaluar el RHS (panic por préstamo inactivo) y ASM imprimía `x` en vez de `xx`. Resource SSA ahora emite la evaluación del RHS antes del `DropOwner` de reemplazo; ambos backends producen `xx`.
- L5 (2026-12-12): Certificación String observada: comparación C/ASM correcta; 5 asignaciones, 5 liberaciones y 0 vivas en ambos; fallo de asignación comprobado en C y ASM con código 101 y diagnóstico esperado; C bajo ASan/UBSan y ASM enlazado con runtimes de sanitización completan el fixture. La secuencia `cargo fmt --all -- --check`, `cargo check --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings` y `cargo build --verbose` pasó. `cargo test --all-targets` obtuvo 339 éxitos y 1 fallo en `codegen::tests::runtime_retires_each_dynamic_list_and_map_element_id_once`. La prueba fuente está sin cambios desde `75c5861`, y ese baseline ya rechaza declaraciones no-import/no-extern como `Struct Record` en Resource SSA C; no se amplió ese soporte por estar fuera de Fase 1.
- L6 (2026-12-12): `bash tests/seguridad/run-security.sh` pasó los grupos de String, List y el rechazo explícito de Map; luego se detuvo en la auditoría generativa porque `colecciones_limites.lang` contiene `Map[String, Int]` y el backend C lo rechaza explícitamente, sin fallback al AST. No se modificó ni ocultó ese límite.
- L7 (2026-12-12): Se actualizaron `docs/BACKENDS_C_ASM.md`, `docs/IR_VEGA_V0.md` y `docs/ARQUITECTURA_COMPILADOR.md` para distinguir el soporte String probado de los límites pendientes, y para retirar afirmaciones obsoletas de ASM sin String o C desde AST.
- L8 (2026-12-12): La revisión independiente detectó que un retorno directo de concatenación (`fn make() -> String: "A" + "B"`) no emitía sus `AllocateString` en Resource SSA y fallaba en C y ASM. El lowering ahora emite el valor String del terminador Return desde Resource SSA; el fixture público diferencial confirma `AB` y el balance actualizado de 6 asignaciones/liberaciones, 0 vivas. `cargo fmt --all`, `cargo fmt --all -- --check`, `cargo check --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings` y `cargo build --verbose` pasaron. `cargo test --all-targets`: 339 pasaron y continúa el único fallo preexistente por `Struct Record` sin lowering C Resource SSA. El runner de seguridad pasó String, List y rechazo explícito de Map; se detuvo luego en `colecciones_limites.lang` por `Map[String, Int]`, fuera de Fase 1. Revisión independiente del caso directo pendiente.
- L9 (2026-12-12): El revisor independiente no pudo ejecutar la revalidación por `Disk quota exceeded` al escribir C/ASM en el directorio temporal; no emitió veredicto. Se limpiaron únicamente sus dos directorios temporales identificados (1,1 GB y 150 MB). La comprobación pública directa posterior de ambos backends pasó y sus salidas coincidieron exactamente con el fixture esperado. T1 sigue `in_progress`: la ejecución directa del padre no reemplaza la revisión independiente requerida para este cambio de ownership.
- L10 (2026-12-12): Tras recuperar espacio temporal, una revisión independiente acotada ejecutó ambos backends mediante la CLI pública. C y ASM compilaron y ejecutaron con código 0; ambas salidas coincidieron byte por byte con el resultado esperado (45 bytes) y entre sí. Veredictos de esta brecha: S1, S2 y S3 superados; el scratch de revisión se limpió. T1 queda `done`. Se mantienen documentados el fallo ajeno de `Struct Record` en `cargo test --all-targets` y el rechazo explícito del fixture `Map[String, Int]` fuera de Fase 1.
- L11 (2026-12-12): La unidad de trabajo se guardó en el commit `d350615` de la rama de fase.
- L12 (2026-12-12): Tras el push a PR #10, CI reveló una aserción obsoleta en `.github/workflows/ci.yml` que todavía esperaba que ASM rechazara String. Se sustituyó por una comparación positiva C/ASM del fixture existente; la secuencia equivalente pasó localmente. Los fallos de CI relacionados con `Struct`, `Map` y `Result` siguen explícitos y fuera del alcance.
- L13 (2026-12-12): La revisión independiente del workflow confirmó que solo se reemplazó el rechazo obsoleto de String por una prueba positiva C/ASM, y que se conserva el rechazo explícito de FFI Rust. La secuencia completa del job de backends (fixture escalar, String y FFI) pasó localmente. T2 queda `done`; commit pendiente.
- L14 (2026-12-12): El arreglo de CI se guardó en el commit `18b34d0`.
