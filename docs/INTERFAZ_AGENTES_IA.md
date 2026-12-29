# Interfaz local para agentes de Vega

> **Arquitectura aprobada; estado mixto de implementación.** La interfaz es neutral al proveedor/modelo/editor y opera sobre servicios locales del compilador Vega. Las rutas listadas como implementadas tienen productores CLI/MCP ejecutables; LSP no está implementado.

La arquitectura de integración con editores y agentes, sus permisos y criterios de aceptación se amplía en [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md). Este documento conserva los contratos JSON, privacidad y fuente canónica; no define un segundo catálogo.

## 1. Reglas

- Las respuestas proceden de compilación, registro de capacidades, símbolos y documentación de la versión instalada.
- Salida legible por máquina con schema versionado; errores/progreso no contaminan JSON de stdout (stderr separado).
- Requests deterministas para entradas equivalentes y con versión/target/backend identificables.
- Paginación/límites/filtros limitan tamaño; todo resultado admite continuación cuando hay más datos.
- Acceso local por defecto; no requiere red ni remite fuente a servicios externos.
- El servidor o CLI no lee secretos arbitrarios del workspace, variables privadas ni `.env` para el contexto.
- Consultas de lectura son el baseline. Build, editar, ejecutar, instalar dependencias o publicar requieren acción explícita, alcance visible y consentimiento de la configuración/cliente.
- Modelo IA es consumidor/proponente, nunca fuente de autoridad normativa.

## 2. Comandos planeados

```sh
vega check --format=json [--diagnostics-schema v2] <project-or-files>
vega build --format=json [--backend c|asm] [--target TARGET] <project>
vega capabilities [query] --format=json
vega docs search QUERY [--format=json]
vega explain CODE [--full|--example] [--format=json]
vega agent-context [--project] [--backend c|asm] [--target TARGET]
```

Implementación observada: `lenguaje --format=json <programa.lang>` produce check exitoso o fallido; `--diagnostic-schema v1|v2` conserva el código estable; `--build --format=json` produce build C/ASM exitoso o fallido; `--test --format=json` compila y ejecuta un caso temporal e informa pass/fail; `--symbols --format=json`, `--capabilities --format=json`, `--agent-context --format=json` y `--proof-status --format=json` exponen datos del AST comprobado o de los registros locales. `--mcp-server` sirve `vega.capabilities`, `vega.proof.status`, `vega.check` y `vega.symbols` por stdio MCP con restricción al workspace. `python3 tests/seguridad/validate_dxax_schemas.py` invoca productores reales, valida resultados exitosos y errores, y prueba mutaciones inválidas y compatibilidad diagnóstica v1/v2. LSP, `vega explain`, búsqueda de documentación, quick fixes y un servicio formal real siguen pendientes.

## 3. Contratos de respuesta

La fuente canónica de schemas está en `docs/schemas/`; los adaptadores CLI/LSP/MCP deben reutilizar estos contratos y no crear envelopes incompatibles:

| Operación | Schema |
|---|---|
| `vega check` | `vega-check-result-v1.schema.json` |
| `vega build` | `vega-build-result-v1.schema.json` |
| Capacidades | `vega-capabilities-v1.schema.json` |
| Agent context | `vega-agent-context-v1.schema.json` |
| Símbolos/firmas | `vega-symbol-signature-v1.schema.json` |
| Tests | `vega-test-results-v1.schema.json` |
| Estado formal | `vega-proof-status-v1.schema.json` |
| MCP tool result | `vega-mcp-tool-result-v1.schema.json` |
| MCP error Vega | `vega-mcp-error-v1.schema.json` |
| Diagnóstico vigente | `vega-diagnostic-v2.schema.json` |
| Diagnóstico compatible histórico | `vega-diagnostic-v1.schema.json` |
| Registro de códigos | `vega-diagnostic-codes-v1.json` |

Los schemas describen payloads Vega. Handshake, framing, negociación y envelope de errores del transporte MCP obedecen la versión MCP fijada por el adaptador, no un protocolo propietario de Vega.



### Check/build

Incluyen `schema`, `ok`, `command`, `compiler`, `language_version`, `project` (si se conoce), `backend`, `target`, `artifacts`/`outputs`, `diagnostics`, `capabilities_used`, `blocked_by` y `timings` opcionales. Un éxito de build significa que el pipeline y toolchain indicados terminaron; no que código matemáticamente esté probado. Formal status se informa solo con certificado VFV comprobado.

Cada diagnóstico nuevo de `diagnostics` cumple [vega-diagnostic-v2.schema.json](schemas/vega-diagnostic-v2.schema.json); consumidores antiguos pueden usar el contrato histórico v1 cuando no se ofrezcan quick fixes protegidos. Un fallo antes de parsear conserva el objeto de respuesta con error de protocolo/CLI y sin diagnóstico fabricado.

### Capabilities

Cada respuesta de capacidad tiene ID estable, tipo de objeto, status, firma/canonical type si corresponde, constraints, ownership/effects, operaciones disponibles, backend/target, limitaciones, fuente de verdad y evidence IDs/version. Las etiquetas (specified, frontend-recognized, IR-represented, verified, implemented, certified, partial, experimental, planned, unsupported) son independientes; un consumidor no debe convertir una en otra.

### Docs search/explain

Resultados incluyen topic/id de documento, versión compatible, título, fragmento corto y cursor. El detalle se solicita por ID/topic; se limita output y no se consulta Internet.

### Agent context

Context v1 es compacto y acotado, con metadata de compilador/proyecto/backend/target, módulos y símbolos visibles, capacidades consultadas o bloqueos y enlaces a documentación local. No replica el manual completo; incluye `next_page`/topics de continuación. Excluye credenciales y configuración no pública. Si no existe manifest de proyecto, informa esa condición sin crear uno.

## 4. Fuente canónica de capacidades

Las capacidades se derivan del mismo metadata que usa el compilador: tipos/firmas resueltos, resource operation/instruction, verifier gates, dispatch real del backend, runtime target profile y evidence tests. Las interfaces CLI/docs/JSON generan vistas de esa fuente. Las descripciones humanas pueden complementar detalles editoriales, pero no declarar soporte por cuenta propia.

Una capacidad backend es `implemented` solo cuando el path de generación y runtime acepta esa construcción. Es `certified` solo cuando hay cobertura de prueba/CI observada para el scope exacto. Las combinaciones genéricas requieren identidad/especialización; no se extrapola de una combinación. La matriz especificado → reconocido → IR representada/verificada → implementado → certificado coincide con el vocabulario actual de Vega.

El plan de fuente del registro, IDs, schema y tooling queda para después de P0. Evita una tabla JSON paralela que duplica la verdad de `typeck`/IR/backend. La materialización futura se diseñará como metadata propia del compilador o fuente versionada consumida por su pipeline y se validará contra el dispatch/emisor.

## 5. Interoperabilidad

### LSP

Adaptador opcional que reutiliza el frontend/compilador y expone publish diagnostics, hover, definition/references, completion/signature help, code actions y docs cuando la capacidad exista. Informa versión LSP y server capabilities negociadas. Los diagnósticos LSP transportan code Vega y referencias de explicación; los fixes respetan versioned document edits y el contrato de quick fixes.

### MCP

Adaptador stdio local implementado con revisión MCP `2025-11-25`, separado del CLI y read-only. Expone `vega.capabilities`, `vega.proof.status`, `vega.check` y `vega.symbols`, y usa los mismos productores DX/AX. No expone build, ejecución ni edición de archivos. El servidor canonicaliza rutas y rechaza paths fuera del workspace. La prueba automatizada ejecuta initialize, tools/list y tools/call exitoso/fallido y valida los envelopes contra los schemas Vega. No afirmar soporte para otras revisiones MCP hasta implementar y probar su negociación.

MCP se inspira en integración de tools/contexto para clientes de modelos, mientras LSP busca reutilizar servicios de lenguaje entre editores. Ambos son adaptadores, no requisitos para que el compilador compile.

## 6. Seguridad y privacidad

- No ejecutar comandos indicados por proyecto al responder consultas de metadata/documentación.
- No interpolar queries en shell; usar APIs tipadas.
- No incluir secretos en agent-context, diagnósticos, logs ni telemetría implícita.
- Limitar tamaños, frecuencia y profundidad de respuesta; manejar cancelación/timeouts.
- Mantener paths URI y permisos del workspace; no leer arbitrariamente fuera del proyecto para obtener contexto.
- Quick fixes revalidan versiones/offsets; reject si cambió el documento.
- MCP remoto (si se agrega) requiere política de transporte/auth propia; servidor local no implica sandbox de código FFI.
- Especificar en el output qué operaciones pueden modificar archivos, compilar o ejecutar.

## 7. Versión y compatibilidad

Todo JSON tiene `schema` con major version. Adiciones compatibles no cambian los códigos ni el sentido de campos existentes; breaking changes incrementan major. Los consumidores ignoran extensiones namespaced y validan major conocido. Los ejemplos exactos se guardan bajo tests de snapshots/version contract. Códigos diagnósticos tienen registro y lifecycle propio (ver DIAGNOSTICOS_Y_EXPLICACIONES.md).

## 8. Política de implementación

Los servicios locales, LSP y MCP se implementarán inicialmente como tooling host en Rust. Self-hosting del compilador no obliga a migrarlos a Vega: pueden permanecer en Rust. La migración de herramientas es selectiva, y requiere equivalencia/gates según [IMPLEMENTATION_LANGUAGE_POLICY.md](IMPLEMENTATION_LANGUAGE_POLICY.md). Lean 4 permanece como kernel formal inicial con su base de confianza explícita.

## 9. Evaluación

MCP stdio ya tiene un adaptador inicial, pero las ampliaciones de herramientas continúan sujetas al roadmap AX4 y a pruebas de seguridad/protocolo. LSP se implementa en AX3 con compatibilidad de editor y reutilización del frontend probadas. Protocol versions se revalidan al iniciar cada ampliación; no se compila el core contra un endpoint web ni una especificación “latest” sin pin.
