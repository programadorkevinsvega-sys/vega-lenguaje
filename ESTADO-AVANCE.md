# Estado de avance de Vega

**Corte documental:** 2026-12-23. **Checkout:** rama `feature/phase-1-1-owner-model-completion`, HEAD `de2e47ce93fb3238b3a370cbee977f103d4eaa2e`; hay cambios locales sin commit en código y documentación. El estado de PR remoto no se verificó en este corte. Esta tabla resume el código/documentación local y no sustituye la certificación integral ni declara que la rama esté sincronizada con el remoto.

## Estado por fase y trabajo relacionado

| Área/fase | Estado documentado en el corte | Qué está cerrado y qué queda |
|---|---|---|
| Fase 1 — String/str | String propietario: subconjunto acotado implementado y con fixtures diferenciales documentados. Parte de str: pendiente. | C/ASM tienen lowering nativo de String raíz. Faltan procedencia/liveness integral de `str`, `len()` con `UIntPtr` normativo, escapes y certificación completa de fallo/limpieza. Esto no habilita todos los métodos del frontend. Fuente: `docs/tipos.md`; `odd/tasks/phase1-string-completion.md`; `docs/contratos_tipos.md` §3; `docs/BACKENDS_C_ASM.md`. |
| Fase 1.1 — modelo de propietarios | En implementación / cierre de auditoría pendiente. | Identidad base e integración de gate/Resource SSA están marcadas implementadas; Projection, prueba negativa integrada de identidad alterada, contratos de llamadas y transferencia/reemplazo/agregados/caminos completos siguen con casillas abiertas. CI `quality` verde sobre el commit final requerido. Fuente: `docs/FASE_1_1_MODELO_COMPLETO_PROPIETARIOS.md`. |
| Fase 2 — escalares | Pendiente/parcial. | La ruta escalar de producción C/ASM admite `Unit`, `Int` y `Bool` dentro de sus subsets. Float/F64 está modelado en IR pero ambos backends lo rechazan. Float32/Float64 y anchuras adicionales reconocidas no tienen lowering integral. `UIntPtr`, normalización de aliases, conversiones y operaciones normativas tienen brechas. Fuente: `docs/tipos.md`; `docs/INVENTARIO_TIPOS.md`; `docs/BACKENDS_C_ASM.md`; `docs/contratos_tipos.md` §2. |
| Fase 3 — agregados | Pendiente/parcial. | Frontend reconoce Struct/Enum; layouts/Drop parciales. Codegen general de agregados en Resource SSA C y ASM sigue pendiente. Tuple/Array no tienen integración fuente completa. Fuente: `docs/tipos.md`; `docs/AUDITORIA_CONSISTENCIA_TIPOS.md`; `docs/contratos_tipos.md` §5. |
| Fase 4 — genéricos/traits | Pendiente. | No hay especialización integral de funciones/métodos/layout/Drop en todos los backends. Fuente: `docs/tipos.md`; `docs/contratos_tipos.md` §§9–10. |
| Fase 5 — Option/Result | Parcial. | Frontend reconoce variantes, match, unwrap y `?`; backend limitado a rutas concretas de Option/Map, no soporte universal. Fuente: `docs/tipos.md`; `docs/INVENTARIO_TIPOS.md`; `docs/contratos_tipos.md` §4. |
| Fase 6 — colecciones | Map T2–T6 completadas para el subconjunto documentado; T7 parcial. La fase completa sigue abierta. | Map tiene implementaciones C/ASM acotadas; C también baja `MapClone` para especializaciones admitidas, mientras ASM lo rechaza. C admite `List[Int]`, `List[String]` y algunos elementos struct con layout verificado; ASM usa List como auxiliar de Map y solo indexa `List[Int]`. List genérico y Set/SortedMap/SortedSet/Deque quedan pendientes. El fallo de `Struct Record` mencionado en el corte anterior no se afirma como vigente aquí. Fuente: `docs/tipos.md`; `odd/tasks/phase-6-map.md`; `docs/BACKENDS_C_ASM.md`; `docs/coleciones_estructuras.md`. |
| Fase 7 — vistas/préstamos | Pendiente. | Falta soporte completo de str/Slice, procedencia, liveness, alias y escapes. Fuente: `docs/tipos.md`; `docs/OWNERSHIP_CFG_V0.md`; `docs/contratos_tipos.md` §§3, 5. |
| Fase 8 — Box/Shared/Weak/Mutex | Pendiente/parcial en frontend. | Faltan layout/runtime/Drop y concurrencia verificados completos. Fuente: `docs/tipos.md`; `docs/INVENTARIO_TIPOS.md`; `docs/contratos_tipos.md` §7. |
| Fase 9 — certificación integral | Pendiente. | Quedan oráculos/corpus integral, auditoría de aceptados, paridad y concurrencia Vega end-to-end. Fuente: `docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md`; `docs/tipos.md`. |

## Evidencia de comprobaciones local

En esta pasada local se ejecutaron correctamente `cargo fmt --all`, `cargo fmt --all -- --check`, `cargo check --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo build --verbose` y `git diff --check`. No se ejecutó `cargo test` ni se consultó GitHub. Estos resultados verifican los comandos locales indicados; no certifican por sí solos la matriz integral ni el estado de CI/PR remoto.

## Reglas de CI y evidencia

- El gate obligatorio de calidad no se omite, salta ni debilita; un fallo bloquea el cierre. Fuente: `AGENTS.md`; `docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md`.
- Para cambios Rust, ejecutar y observar en este orden: `cargo fmt --all`; `cargo fmt --all -- --check`; `cargo check --all-targets`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo build --verbose`. Todos deben terminar correctamente. Fuente: `AGENTS.md`.
- Para certificación integral, CI debe ejecutar en una sola pasada las etapas de formato/build/lints/tests, typeck/ownership, contratos, vistas, Drop con C generado y ASan/UBSan, fuzzing/reducción, generación/oráculos, C/ASM diferencial y concurrencia Vega con TSan donde aplique. Fuente: `docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md`, “Una sola pasada de CI”.
- `VERIFICADO` requiere evidencia ejecutada y observada. Evidencia histórica en un documento de tarea no sustituye la comprobación del estado actual cuando se haga el corte del backlog. Fuente: `AGENTS.md`; `docs/tipos.md`.
- No borrar ni omitir fixtures o suites para lograr CI verde; registrar baseline/fallo preexistente y no atribuirlo a otra capacidad sin evidencia. Fuente: `docs/OWNERSHIP_SAFETY_ROADMAP.md`; `docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md`; tareas de `odd/tasks/`.

## Reglas de PR y ramas

- Mantener el job `quality` obligatorio; no modificar protecciones de rama sin autorización. Fuente: `AGENTS.md`, “Certificación integral de seguridad”, §12.
- No fusionar el PR #10 ni modificar `main` sin autorización expresa indicada en `docs/FASE_1_1_MODELO_COMPLETO_PROPIETARIOS.md`, §§7 y 9.
- Fase 1.1 se cierra solo cuando el punto activo está integrado en el pipeline, cuenta con pruebas positivas/negativas/regresión, no deja estados ambiguos, y el gate `quality` está verde en el commit final. Fuente: `docs/FASE_1_1_MODELO_COMPLETO_PROPIETARIOS.md`, §§8–9.
- Un PR de implementación debe describir con precisión qué está especificado, implementado, conectado a producción y certificado; no declarar paridad o seguridad global desde pruebas aisladas. Fuente: `docs/ARQUITECTURA_COMPILADOR.md`; `docs/ESPECIFICACION_V0.md`; `docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md`.

## Trazabilidad

Este archivo mantiene el estado observado separado de los requisitos objetivo de `PRD.md`. Los umbrales no funcionales marcados como propuestas en el PRD siguen pendientes de aprobación.
