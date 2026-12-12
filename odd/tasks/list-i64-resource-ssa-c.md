Objetivo: Implementar el subconjunto existente de `List[Int]` directamente desde Resource SSA al backend C, sin fallback al AST.
Rama: `feature/phase-1-1-owner-model-completion`
Entrega: `ask-on-risk`; runner de seguridad y comandos Cargo obligatorios. Estimación inicial: 350–500 líneas modificadas.

## Specs

### S1 — Resource SSA → Backend C para List[Int]

> "ahora vamos a agregar ese que falta lo vamos a agregar asi como se hizo con String"

Implementar `List[Int]` (`List[I64]` en la IR) en el backend C de Resource SSA, cubriendo el subconjunto que ya implementan Vega y el backend C histórico: literales, lectura e indexación segura, asignación indexada, `len`, `is_empty`, `push`, `pop`, `get`, `contains`, `clear`, `clone`, iteración y `match` de `Option[Int]` requerido por `get`/`pop`. Consumir las instrucciones Resource SSA y conservar sus verificaciones; no reconstruir ownership desde AST. Conectar almacenamiento, IDs dinámicos y destrucción al runtime. Las operaciones que no tengan lowering completo deben rechazarse explícitamente.

Checks: prueba de integración positiva y negativa por la interfaz CLI; compilar/ejecutar C bajo ASan/UBSan; comprobar IDs dinámicos creados/retirados y saldo de memoria; conservar la regresión del fixture existente.

### S2 — Alcance elegido y tipos no soportados

> "Todo el subconjunto List[Int] implementado por Vega, incluyendo el caso del fixture y mutaciones"

El alcance es `List[Int]` únicamente, incluyendo el caso del fixture que contiene List. `Map`, otras listas tipadas y tipos no soportados quedan fuera; no se eliminan ni se ocultan sus rechazos. La validación no debe alterar ni filtrar el fixture mixto existente para fingir que toda la suite pasó.

Checks: comprobar errores explícitos para capacidades/tipos fuera de alcance; ejecutar el runner completo y reportar cualquier bloqueo fuera de alcance sin cambiarlo.

### S3 — Reportar límites sin ocultarlos

> "si algun tipo no es soportado me avisas no vas a eliminar nada ni a tapar ni ocultar nada"

Preservar las pruebas y diagnósticos existentes. No eliminar tests, relajar filtros, añadir fallbacks ni cambiar los rechazos de `Map` u otros tipos para hacer pasar el subconjunto de List.

## Tasks

- T1 — S1-S3: Implementar List[Int] en Resource SSA C, runtime, pruebas y documentación; route: inline; status: done; risk: item 2 (transferencias de ownership y destrucción afectan la seguridad de memoria); commit: `a6d2efc`.

## Log

- L1 (2026-12-12): "ahora vamos a agregar ese que falta lo vamos a agregar asi como se hizo con String"
- L2 (2026-12-12): Selección del usuario: "Todo el subconjunto List[Int] implementado por Vega, incluyendo el caso del fixture y mutaciones".
- L3 (2026-12-12): "si algun tipo no es soportado me avisas no vas a eliminar nada ni a tapar ni ocultar nada"
- L4 (2026-12-12): El audit existente falla primero en `List[I64]`; el fixture también incluye `Map[String, Int]`, que queda fuera de este alcance. La prueba de String Resource SSA C y la regresión sin fallback pasaron antes de iniciar este trabajo.
- L5 (2026-12-12): Implementado el subconjunto acordado y corregida la transferencia de una List local a SSA al retornar desde `relay`. Pasaron `cargo fmt --all -- --check`, `cargo check --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings` y `cargo build --verbose`. El runner pasó las comprobaciones independientes de ownership, String Resource SSA, List[Int] con ASan/UBSan, contabilidad de IDs/almacenamiento y rechazo explícito de Map; luego terminó con código 1 al alcanzar el fixture generativo existente `Map[String, Int]`, que permanece fuera del alcance y rechazado sin fallback. La emisión C para String y un programa escalar fue idéntica a HEAD. Revisión independiente: sin bloqueos; confirmó S1-S3 y observó el mismo límite de Map.
- L6 (2026-12-12): Commit de implementación y pruebas: `a6d2efc`.
