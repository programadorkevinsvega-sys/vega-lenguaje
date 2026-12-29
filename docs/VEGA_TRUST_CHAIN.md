# Registro arquitectónico de confianza de Vega

> Esta matriz documenta qué evidencia debe registrarse; no certifica por sí misma ningún componente. El estado real se actualiza con artefactos ligados a un commit concreto.

La semántica de la confianza y los niveles son canónicos en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md). Bootstrap, artefactos y reconstrucción están en [VEGA_VERIFIED_BOOTSTRAP.md](VEGA_VERIFIED_BOOTSTRAP.md). Se prohíbe abreviar “compila”, “reproducible”, “test pasó” y “demostrado” como una sola etiqueta.

| Componente | Estado arquitectónico actual | Evidencia que existe o debe registrarse | Límite/hipótesis |
|---|---|---|---|
| Semántica Vega | Especificada en documentación normativa; formalización mecanizada pendiente | Revisión/versión de especificación y teoremas VFV futuros | Correspondencia del modelo formal con intención y reglas aún no mecanizadas |
| Frontend, typeck, ownership | Implementados parcialmente según alcance observado; validados por tests/CI, no demostrados | commit, gates, fixtures, matrices de capacidades | Parsers/checkers y reglas fuera de subconjuntos probados |
| Verified IR/Resource SSA | Modelo/verificador v0 implementado en subconjuntos; formal proof pendiente | versión de IR, verificador, pruebas y transformaciones | No todas las rutas/codegen consumen aún la misma IR low-level |
| Generadores C y ASM | Implementación acotada; validación por pruebas, no prueba matemática | target, ABI, fixture y CI por operación | Herramientas externas, runtime, diferencias de alcance |
| Backend nativo futuro | Planificado | Teoremas/artefactos todavía no aplican | Implementación inexistente |
| Runtime y allocators | Implementación/observación por subconjunto; no formalmente demostrados | versiones, tests de memoria y auditoría | UB/errores de runtime y comportamiento host |
| VFV kernel inicial | Arquitectura decide Lean 4 fijado; integración pendiente | versión, imports, axiomas, opciones y pruebas futuras | Correctitud del kernel binario/toolchain como hipótesis hasta formalizarla |
| Certificados | Formato/flujo planeado | digest, raíz del teorema, cierre de imports y resultado del kernel | Texto/modelo IA no es certificado aceptado |
| Build/toolchain, C compiler, assembler, linker | Confiados/registrados al ejecutar builds, no formalmente probados por Vega | versiones, hashes, flags, provenance | La procedencia/rebuild no demuestra semántica del tool |
| CPU, ISA, OS, loader | Hipótesis de plataforma por target | perfil/versión y pruebas disponibles | Conducta física/firmware/OS fuera de modelo salvo prueba explícita |
| FFI/dependencias externas | Frontera confiada por contrato, no demostrada por declarar firma | manifiestos, hashes/build y pruebas de conformidad | La biblioteca puede violar su contrato; aislamiento requiere proceso |
| Agentes IA, LSP, MCP | Adaptadores futuros; no autoridad de corrección | versiones/schema y tests futuros | Modelo/proveedor puede producir información falsa |
| Builds reproducibles | objetivo futuro | entradas cerradas y rebuild independiente bit a bit | Identidad reproducida no equivale a corrección |

## Esquema mínimo de registro futuro

Cada registro debe contener `component_id`, `version`, `source_revision`, `target_profile`, `evidence_status`, `claim_scope`, `input_digests`, `dependency_digests`, `toolchain`, `certificate_id` si existe, `verification_result`, `assumptions`, `limitations` y fecha/identidad de la ejecución. Es un diseño, no un formato implementado.

La matriz no se copia a LSP/MCP como catálogo independiente: DX/AX mostrará vistas de este registro y metadata canónica del compilador, con versionado descrito en [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md). Roadmap: [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md).
