# Roadmap de Vega Developer & Agent Experience

> **Compromiso aprobado.** DX/AX es una fase posterior a P0, no una idea opcional. Mientras P0 permanezca abierto, solo se documenta la arquitectura y se continúa el gate P0. Tras cierre real, el primer incremento de implementación será DX1 sin nueva aprobación de la misión.

Arquitectura: [EXPERIENCIA_DESARROLLADOR_AGENTES.md](EXPERIENCIA_DESARROLLADOR_AGENTES.md). Contratos: [DIAGNOSTICOS_Y_EXPLICACIONES.md](DIAGNOSTICOS_Y_EXPLICACIONES.md) y [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md). Las misiones completas estan conservadas en [MISION_DX_AX_COMPLETA.md](MISION_DX_AX_COMPLETA.md) y [MISION_I18N_NATIVA_COMPLETA.md](MISION_I18N_NATIVA_COMPLETA.md).

La integración LSP/MCP se amplía en [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md); sus fases IA-1/IA-2/IA-3 no cambian el orden DX1–DX6 definido aquí. El roadmap integrado con paralelismo y Verified Bootstrap es [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md).

La implementación host inicial en Rust y la política de migración selectiva tras self-hosting están en [IMPLEMENTATION_LANGUAGE_POLICY.md](IMPLEMENTATION_LANGUAGE_POLICY.md). LSP/MCP pueden permanecer en Rust y MCP es opcional.

## 1. Gate para iniciar implementación DX1

El gate de P0 es observable sobre un commit concreto y exige simultáneamente:

1. Fixtures positivos obligatorios con paridad C/ASM en el subset declarado.
2. Auditoría diferencial `tests/seguridad/audit_accepted_backends.py` con código 0 y sin etiquetas positivas falsas ni aceptación unilateral.
3. `tests/seguridad/run-security.sh` con código 0.
4. Inventario ASM exhaustivo conectado a generación, con todo Supported bajado realmente y rechazo explícito de lo no soportado.
5. Contabilidad de memoria en los criterios exigidos: balance y cero recursos/punteros inválidos.
6. Ninguna prueba, fixture o criterio reducido/eliminado.
7. CI verde en el commit exacto: quality/Clippy, tests, ABIs, backends, ejemplos y seguridad según workflows del PR.
8. Ningún bloqueador del alcance P0 pendiente ni paridad reclamada fuera de evidencia.
9. Cada schema DX/AX activo tiene al menos un productor real y prueba de compatibilidad sobre su salida. La cobertura ejecutable actual está en `tests/seguridad/validate_dxax_schemas.py`: check success/error, diagnósticos v1/v2, build success/error, tests pass/fail, symbols, capabilities, agent-context, proof-status, y envelopes MCP success/error. Esta evidencia acredita conformidad de formato, no que todas las interfaces DX/AX planeadas existan ni que las obligaciones formales estén probadas.

Hasta cumplir todo, P0 está abierto; no empieza DX1. El estado de cada CI se debe consultar por commit. La incidencia `clippy::items-after-test-module` se corrigió moviendo el módulo de pruebas al final de `src/asm_string_codegen.rs` y Clippy pasó en el run 52463890170; ese run falló `cargo fmt --check`, por lo que los jobs dependientes fueron omitidos. P0 sigue abierto hasta que formato y todas las suites vuelvan a pasar en el mismo commit.

## 2. Fases

| Fase | Dependencias | Entregables | Salida verificable |
|---|---|---|---|
| DX1 — Diagnóstico canónico y schema | P0 cerrado | Modelo/registry central usado por componentes, IDs estables, JSON Schema v1, renderers texto/JSON y compat tests. | Cero colisiones; todos los diagnósticos públicos del scope tienen schema válido y fixtures; legacy output compatible según decisión explícita. |
| DX2 — `vega explain` | DX1 | Registro local de explicaciones, búsqueda por código, `--full`, `--example`, JSON y ejemplos/versiones. | Sin red; código desconocido honesto; cada código público tiene regla, explicación y docs. |
| DX3 — Registro real de capacidades | DX1 | Queries de tipo/op/trait/backend/target, estados y restricciones de metadata. | Capabilities coinciden con pipeline y dispatch; pruebas detectan overclaim; no duplicación de fuente. |
| DX4 — Docs canónicas y fixtures | DX2/DX3 | Docs/API catalog generado/validado, ejemplos completos/positivos/negativos por feature. | Ejemplos implementados compilan o rechazan como se declara; docs offline/versionadas y sin capacidad fantasma. |
| AX1 — `agent-context` y JSON | DX1–DX4 | Contexto acotado, proyecto, target/backend, capacidades, bloqueos, paginación. | Fixtures deterministas, bounded output, privacidad/secret tests y schema validation. |
| AX2 — Semántica consultable | AX1/DX3 | Símbolos, firmas, tipos, documentación, dependencia y contratos a través de API local neutral. | Resultados ligados a snapshot/commit y test de queries/ambigüedades. |
| AX3 — LSP | AX1/AX2 | Adaptador LSP con versión fijada, negotiation, diagnósticos, hover y consultas/fixes soportadas. | Interop tests con cliente de referencia; misma regla/message/code/metadata del core. |
| AX4 — MCP opcional | AX2; utilidad confirmada | Adapter de tools/resources read-only inicialmente con schema/permissions. | Spec version pin, transport/security tests, no dependencia del compiler, modelo o MCP. |
| DX5 — Quick fixes seguros | DX1/DX2 y checker | Edits versionadas, categorías de seguridad, explicación de efectos. | Cada fix tiene positive/negative fixtures, revalidación y no semántica silenciosa. |
| DX6 — Templates y recetas | DX3/DX4; APIs realmente disponibles | `vega new`, templates para capacidades existentes, recetas y compile/test/deploy guidance. | Cada template funciona en CI y reporta limitaciones; no inventa APIs o pasos de deployment. |

## 2.1 Internacionalizacion nativa

La internacionalización humana forma parte de las superficies DX/AX, no de una ruta paralela ni de una semántica distinta del lenguaje. Su alcance completo se conserva en [MISION_I18N_NATIVA_COMPLETA.md](MISION_I18N_NATIVA_COMPLETA.md).

La implementacion se distribuye sobre las fases existentes:

| Parte i18n | Fase existente | Dependencia y entregable |
|---|---|---|
| Registro central, catálogo en inglés/español y fallback | DX1 | P0 cerrado; IDs estables, argumentos tipados, severidad/códigos/spans intactos y validación de catálogo |
| Explicaciones y textos tutoriales | DX2 | DX1; búsqueda y salida por idioma sin cambiar JSON/códigos técnicos |
| Capabilities y documentación localizada | DX3/DX4 | Metadata real; texto humano localizado, nombres técnicos y JSON inalterados |
| Quick fixes localizados | DX5 | Core diagnóstico; edición validada y semántica sin cambios |
| Configuración, CLI y plantillas | DX6 | DX1; `--lang`, `vega.toml`, preferencia global, precedencia, y plantillas localizadas |
| LSP localizado | AX3 | Core DX y servicio local; textos humanos respetan proyecto, protocolo y posiciones permanecen estables |
| MCP/agent-context canónico | IA-3/AX1–AX2 | Inglés como superficie machine-facing; nombres de campos, schemas y contratos no se traducen |

No inicia ninguna PR de i18n antes del cierre P0. No se debe presentar soporte parcial de `--lang`, dos catálogos de ejemplo o traducciones directas dispersas como implementación completa. El cierre de i18n requiere configuración persistente, CLI humana localizada, diagnósticos completos, plantillas, integración LSP donde corresponda, MCP inglés, fallback probado y validador de catálogo en CI.

El orden se puede ajustar por dependencias demostradas; ningún incremento se borra. DX5 puede desarrollarse antes/después de adaptadores únicamente si sus gates pasan.

## 3. Gate de calidad continuo

- Cada code público tiene un owner y explicación estable.
- JSON native valida contra su schema en tests; breaking changes requieren versión mayor y migration.
- SARIF se deriva del diagnóstico nativo y nunca pasa a ser la fuente de verdad.
- LSP/MCP usan consultas y diagnósticos del core, no mapean reglas aparte.
- Registry de capabilities refleja ejecución/dispatch reales y exactitud por target.
- Correcciones automáticas enumeran diff/efectos y revalidan.
- Docs/example versions y capabilities no contradictorios se comprueban por CI.
- No afirmar resultados formales salvo certificado verificado; no usar test como prueba matemática.
- P0 regressions siguen en el CI de toda fase DX/AX y nunca se relajan por UX.

## 4. Expansión del ecosistema

Plantillas Backend/API/gRPC/CLI/Fullstack, Vega Web/Data/RPC/Runtime, Protobuf, bases de datos, IA y ciencia entran por paquetes/APIs reales con contrato, ownership, backend compatibility y testing. La UX informa planificado/no soportado sin declarar APIs disponibles. La interfaz no incorpora lógica específica de modelos/proveedores.
