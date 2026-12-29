# Roadmap: AI, paralelismo, hardware y Verified Bootstrap

> **Decisión arquitectónica aprobada.** Esta es una ampliación comprometida y posterior al gate P0. No es implementación ni un cambio a la semántica actual.

## 1. Gate P0

No inicia ninguna implementación de esta ampliación hasta que, en el commit exacto: auditoría diferencial termina con código 0; todos los positivos requeridos tienen paridad C/ASM dentro del subset; negativos son rechazados; seguridad y contabilidad de memoria pasan; inventario ASM exhaustivo está conectado y cada `Supported` se ejecuta realmente; ninguna prueba/criterio se debilitó; validaciones y CI están verdes; no hay bloqueadores P0. El estado P0 es **abierto** hasta verificar todo el gate en un mismo commit. En el run 52463890170 Clippy pasó después de corregir el orden del módulo de pruebas ASM, pero `cargo fmt --check` falló y `quality`/las suites dependientes fueron omitidas. Esta referencia es una observación de ese run, no un estado permanente.

La política de implementación inicial y migración selectiva está fijada en [IMPLEMENTATION_LANGUAGE_POLICY.md](IMPLEMENTATION_LANGUAGE_POLICY.md): tooling/compiler host en Rust inicialmente, kernel formal Lean 4, y ninguna obligación de migrar LSP/MCP a Vega tras self-hosting.

## 2. Fases comprometidas

| Fase | Dependencias | Entregables | Criterio de salida |
|---|---|---|---|
| IA-1 Servicios locales | P0 cerrado; DX1–DX4 según [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md) | Queries canónicas de proyecto, símbolos, firmas, docs, diagnósticos y capabilities | Contratos/schema probados; datos coinciden con compilador y límites/privacidad pasan |
| IA-2 LSP | IA-1/AX1–AX2 | Adaptador LSP sobre servicios | Interop, negociación, cancelación, diagnósticos y edits versionados correctos |
| IA-3 MCP | IA-1/AX2 | Adaptador opcional MCP | Versiones fijadas, permisos, workspace, límites y no-provider coupling probados |
| VF1–VF8 | P0 y orden de [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md) | Semántica, kernel, contratos, lowering, Resource SSA, backend, cadena integral | Cada etapa cumple sus pruebas/certificados; bootstrap espera kernel funcional |
| Parallel-1 | P0; semántica formal y ownership existente | Modelo de memoria, scheduling, sincronización, error/cancelación | Reglas y negativas formalizadas; no habilita syntax por documentos |
| Parallel-2 CPU/SIMD | Parallel-1 + tipos/IR y regla numérica | Primer subset acotado, dispatch por target | Equivalencia/contract numérico, tests reales y evidencia formal declarada con precisión |
| Parallel-3 datos multidimensionales | tipos/contracts/IR definidos | Operaciones Matrix/Tensor/NDArray acotadas | Shapes/layout/límites/Drop y targets integrados de extremo a extremo |
| Parallel-4 GPU | Parallel-1/3, memory spaces y backend contracts completos | Primer target/API elegidos mediante evaluación actual | Transferencias, fallos, lifetimes, kernels, test device/toolchain y preservación probados |
| Bootstrap B0–B2 | VFV kernel y bundles versionados | raíz, builds/provenance, validación independiente | Rechazo de cert inválido/axioma no permitido; dependencias fijadas |
| Bootstrap B3–B4 | B0–B2 | reconstrucción reproducible y pruebas de preservación del proceso | rebuild independiente y teoremas exactos con alcance ligado a artefactos |
| Bootstrap B5 | B4 + self-hosting aprobado por sus gates existentes | migración incremental/rebuild de herramientas en Vega | Equivalencia, bootstrap independiente y confianza no circular |

## 3. Orden de ejecución

Tras P0, LSP/MCP solo empiezan cuando servicios locales canónicos existan. La formalización paralela puede diseñarse durante VFV según dependencias, pero la ejecución concurrente no precede al modelo formal de ownership/memoria. GPU no precede al modelo de paralelismo, tipos/layouts y transferencias. Verified Bootstrap empieza después de que el núcleo formal opere con bundles reproducibles; no se declara formal hasta que existan demostraciones de las etapas que reclame.

Las fases independientes pueden progresar en paralelo solo si no requieren decisiones semánticas pendientes ni duplican servicios/IR. El orden concreto por PR preserva gates permanentes de P0.

## 4. Evidencia, estado y fuentes canónicas

| Área | Documento canónico | Estado actual |
|---|---|---|
| LSP/MCP/servicios IA | [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md), [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md) | Diseñado; no implementado |
| Concurrencia | [COMPUTACION_PARALELA_VEGA.md](COMPUTACION_PARALELA_VEGA.md), [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md) | Requisitos normativos; no hay soporte general declarado |
| SIMD/GPU/targets | [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md) | Arquitectura futura; no declarar backends soportados |
| Kernel/semántica formal | [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md), [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) | Decidido/documentado; implementación VFV pendiente |
| Confianza/bootstrap | [VEGA_VERIFIED_BOOTSTRAP.md](VEGA_VERIFIED_BOOTSTRAP.md), [VEGA_TRUST_CHAIN.md](VEGA_TRUST_CHAIN.md) | Diseño pendiente de etapas; no certificado |

La matriz de confianza usa los cinco estados VFV. Por fase se informa además: decisión aprobada, especificación, reconocimiento frontend, IR representada/verificada, backend/runtime implementado, certificado formal, reproducción y pendiente; no se colapsan niveles. Tests y benchmarks son evidencia empírica, nunca demostraciones.

## 5. Política de actualización

Cada feature requiere actualizar fuente canónica, capacidades DX/AX generadas desde metadata real, especificación si cambia semántica, IR/verificador, backends aplicables, pruebas positivas/negativas y evidencia de confianza. No se publican nombres de APIs, targets, comandos o kernels como disponibles antes del gate correspondiente. La misión original íntegra está en [MISION_AI_PARALLEL_BOOTSTRAP_COMPLETA.md](MISION_AI_PARALLEL_BOOTSTRAP_COMPLETA.md).
