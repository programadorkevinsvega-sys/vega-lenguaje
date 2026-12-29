# Experiencia de desarrollo para humanos y agentes (DX/AX)

> **Decisión arquitectónica aprobada.** Vega diseñará su experiencia de desarrollo para programadores y agentes compatibles, sin depender de un proveedor de IA, modelo, editor o protocolo específico. Este documento y sus referencias fijan el diseño; no afirman que las herramientas aquí descritas ya estén implementadas.

## 1. Objetivo

Vega debe explicar qué permite, qué rechaza, por qué aplica una regla y cómo resolver el problema dentro del lenguaje. El compilador y el ecosistema serán fuentes de verdad consultables: documentación, APIs, contratos, diagnósticos y capacidades deben corresponder a las reglas y al estado real de código.

Un agente no debe descubrir soporte por ensayo y error ni asumir equivalencia con Rust, C, Python u otro lenguaje. Un programador tampoco debe necesitar buscar externamente la semántica ordinaria de Vega. Las referencias a otros ecosistemas sirven como contexto, nunca como autoridad para las reglas de Vega.

## 2. Compatibilidad arquitectónica

DX/AX se apoya en el frontend común, la semántica única, los tipos, ownership y lifetimes de Vega, Verified IR y Resource SSA canónicas, y los backends existentes. No crea otro parser, type checker, modelo de ownership, catálogo manual de capacidades ni IR ejecutable. Un adaptador de editor o agente consume el mismo resultado del compilador.

La especificación normativa sigue siendo [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md); el estado de tipos está en [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md) y [contratos_tipos.md](contratos_tipos.md). La formalización de garantías matemáticas se rige por [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md): un test, un análisis estático o un diagnóstico informativo nunca se llama prueba formal.

## 3. Principios de producto

1. **Exactitud antes que volumen.** La respuesta explica solo lo que los hechos y contratos realmente permiten afirmar.
2. **Una fuente canónica.** Diagnósticos, capacidades, APIs y documentos se derivan del registro/componente dueño de cada dato; no se mantienen catálogos que se contradigan.
3. **Explicación por niveles.** Error breve y local en la salida humana; detalle tutorial bajo demanda y forma estructurada completa para herramientas.
4. **Local y determinista.** Compilar, consultar capacidades y explicar códigos funciona sin red ni modelo conectado.
5. **Neutralidad.** El CLI/JSON es la base; LSP, MCP y editores son adaptadores opcionales.
6. **Sin semántica oculta.** Quick fixes nunca agregan Clone, `mut`, `own`, locks, conversiones, boxing ni cambios de lifetime sin declarar el efecto.
7. **Versionado.** Esquemas, códigos, documentación y catálogo de capacidades tienen versiones y reglas de compatibilidad.
8. **Alcance honesto.** Especificado, reconocido, representado/verificado, implementado, certificado, parcial, experimental, planificado y no soportado son estados diferentes.

La internacionalización humana sigue una regla adicional: el idioma puede localizar texto presentado al programador, pero no altera identidad del diagnóstico, severidad, span, sintaxis Vega, nombres de APIs, campos JSON, schemas ni contratos. Catálogos, fallback y resolución de idioma se centralizan; no se permiten condicionales ni cadenas traducidas repartidas por los backends. El alcance completo y su distribución por fases están en [MISION_I18N_NATIVA_COMPLETA.md](MISION_I18N_NATIVA_COMPLETA.md) y [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md).

## 4. Experiencia de diagnóstico

Todos los componentes del compilador producirán diagnósticos a través de un modelo central: lexer, parser, nombres, typeck e inferencia, ownership/loans/lifetimes, traits/generics, monomorfización, Verified IR/Resource SSA/layout/Drop, backends, ABI/FFI, runtime y futuro verificador formal. Cada diagnóstico tendrá origen, código registrado, span principal si existe, ubicaciones relacionadas, explicación y enlaces al contenido oficial.

Los mensajes tutoriales explicarán la operación concreta, la regla incumplida, el estado esperado/encontrado, alternativas válidas y sus consecuencias. La terminal puede mostrar una versión corta. `vega explain CODE` mostrará la ficha completa, sin requerir Internet. Véase [DIAGNOSTICOS_Y_EXPLICACIONES.md](DIAGNOSTICOS_Y_EXPLICACIONES.md) y el contrato JSON Schema [vega-diagnostic-v1.schema.json](schemas/vega-diagnostic-v1.schema.json).

Un diagnóstico sintáctico puede carecer de una regla semántica aplicable y un error interno de IR puede no tener un span de fuente directo; el esquema indicará esas ausencias claramente. No se inventan ubicaciones, estado esperado ni correcciones.

## 5. Capacidades y APIs reales

El registro de capacidades será consultable desde CLI y JSON. Cada tipo, método u operación podrá informar su firma, constraints, ownership/efectos, etapas de soporte, backend, target, pruebas/evidencia y limitaciones. La salida distinguirá estado especificado, reconocido por frontend, representado, verificado, implementado por componente, certificado, parcial, experimental, planificado o no soportado.

La fuente canónica debe estar ligada a los metadatos e inventarios de implementación usados por el compilador. La simple presencia en parser/typeck, documentación o tabla de nombres no demuestra codegen. En particular, la capacidad de un backend debe coincidir con el dispatch/emisor real y sus gates. Las vistas legibles de documentación se generan o validan contra el mismo catálogo. El contrato completo está en [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md).

Comandos futuros, aún no disponibles:

```sh
vega capabilities
vega capabilities --format=json
vega capabilities types
vega capabilities type String
vega capabilities type List
vega capabilities backend c
vega capabilities backend asm
vega capabilities target x86_64-linux
```

## 6. Documentación oficial y ejemplos

La distribución local de Vega expondrá explicación normativa, guías de proyecto, catálogo de APIs, matriz por backend/target y ejemplos positivos/negativos. La documentación no publicará una firma como API utilizable si typeck, IR, runtime/backend o pruebas no la soportan. El estado parcial/planned debe ser visible al lado de la explicación.

Los ejemplos canónicos llevan versión/commit y estado (compilable, rechazo esperado, tutorial conceptual o planificado). Los ejecutables se compilan en CI cuando el feature está implementado. Los ejemplos negativos prueban diagnóstico y código esperados. No se copia sintaxis de otros lenguajes como si implicara la misma regla en Vega.

El horizonte documental abarca fundamentos, organización de proyectos, backend, HTTP, bases de datos, RPC/gRPC/Protobuf, IA/ciencia y FFI; cada módulo se describe como disponible únicamente tras contar con implementación y contrato. Esta lista de temas no crea bibliotecas ni APIs.

## 7. Herramientas para agentes

CLI determinista propuesto, no implementado todavía:

```sh
vega agent-context
vega agent-context --format=json
vega agent-context --project
vega agent-context --backend c
vega agent-context --backend asm
vega check --format=json
vega build --format=json
vega docs search "ownership"
vega explain VEGA-E-OWN-001
```

`agent-context` devolverá un resumen acotado con versiones, target/backend, configuración relevante, módulos, APIs/capacidades consultadas y bloqueos. Tendrá límites de tamaño, filtros y paginación; no volcará todos los documentos ni secretos del entorno.

Una interfaz local de consultas semánticas compartirá los contratos usados por CLI. Los adaptadores LSP pueden exponer diagnósticos, hover, símbolos, firmas, acciones y documentación para varios editores. MCP podría ofrecer herramientas/recursos para clientes de agentes, de forma opcional. El core no dependerá de LSP, MCP, HTTP ni un proveedor/modelo; inicialmente las consultas serían de lectura. Cualquier acción con efecto exige confirmación/configuración explícita y respeto por el workspace.

## 8. Correcciones automáticas

Las sugerencias se clasifican como aplicables automáticamente, seguras con confirmación, alternativa manual o sin fix demostrado. Una edición automática debe enumerar rangos y texto, explicar qué propiedad conserva, coste, asignación, cambios de ownership/lifetime y consecuencias. Si una transformación no puede demostrar que mantiene la semántica esperada, no se ejecuta como fix automático.

No se aplica una recomendación destructiva o de build por el hecho de estar conectados a un agente. La IA puede elegir entre fixes y explicar, pero el compilador valida cada edición con el mismo frontend y gates.

## 9. Integración formal

Las salidas deben separar (a) regla verificada por análisis, (b) chequeo runtime, (c) test diferencial, (d) contrato formal, (e) propiedad probada por kernel y (f) transformación del compilador formalmente demostrada. Los resultados de Vega Formal Verification mostrarán ID de objetivo, bundle/certificado, dependencias y estado. Ningún diagnóstico convierte “pasó test” en “demostrado matemáticamente”.

## 10. Fases y orden

El trabajo de implementación DX/AX comienza después del cierre real de P0 definido en [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md). Antes de esa puerta, se permite esta documentación; se preservan los gates P0 y no se implementan nuevos CLI, esquemas del pipeline ni diagnósticos funcionales como distracción.

## 11. Referencias de interoperabilidad

SARIF 2.1.0 Plus Errata 01 es un formato estándar para intercambiar resultados de análisis; se ofrecerá como salida adicional cuando haya un caso de integración, sin desplazar el contrato nativo Vega ([OASIS SARIF](https://www.oasis-open.org/standard/sarifv2-1-os/)). LSP 3.18 sirve como adaptador neutral entre herramientas/editor y un language server reutilizable ([LSP 3.18](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.18/specification.md)). MCP se evaluará como adaptador opcional versionado para herramientas/contexto de agentes, nunca como dependencia del compilador ([MCP specification](https://modelcontextprotocol.io/specification/2026-07-28)).

Estas referencias norman interoperabilidad, no la semántica de Vega. Al iniciar cada fase, la versión de protocolo se vuelve a comprobar y fija; no se asume que un enlace `latest` sea reproducible.
