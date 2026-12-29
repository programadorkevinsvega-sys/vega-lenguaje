# Diagnósticos y explicaciones de Vega

> **Diseño aprobado, no implementado.** El modelo futuro cubre todo el pipeline y tiene contrato de máquina versionado. Los diagnósticos actuales no se deben describir como completos hasta migrar emisores, registry, CLI y pruebas.

## 1. Modelo común

Un diagnóstico es un dato con productor y contexto, no una cadena improvisada. Cada instancia contiene, cuando la evidencia existe: código estable, categoría, severidad, título/mensaje, origen, span principal, spans relacionados, qué ocurrió, por qué viola una regla, expectativa, hecho detectado, acciones permitidas/prohibidas, fixes clasificados, referencias de documentación y contexto de compilación.

Los campos cuya información no se conoce se omiten o se representan como `null` según el schema; no se infiere. Terminal e IDE pueden ocultar explicación extendida para reducir ruido; la explicación completa sigue disponible en JSON/`vega explain`.

## 2. Categorías y códigos

Familias iniciales (familias, no códigos individuales):

```text
SYNTAX NAME TYPE INFER OWN BORROW LIFETIME GENERIC TRAIT MOVE DROP
RESOURCE IR BACKEND ABI FFI RUNTIME PROTOCOL VERIFY PROJECT DEPENDENCY
```

Forma reservada propuesta: `VEGA-E-<FAMILY>-<NNN>` para errores; las severidades distintas usarán namespaces asignados por registro, no reutilizarán un code. Ejemplos de categorías de registro: `VEGA-E-OWN-001`, `VEGA-E-TYPE-003`, `VEGA-E-BORROW-002`. Estos ejemplos ilustran la forma, no afirman que estén asignados o emitidos hoy.

Un archivo de registro versionado asignará código, dueño del área, categoría, título estable, documentación canónica, estado, fecha de introducción/deprecación y fixtures. Reglas:

- El código asignado nunca cambia de significado ni se recicla.
- Una corrección editorial del mensaje no cambia el código.
- Un cambio incompatible de significado obtiene código nuevo y referencia de reemplazo.
- Rangos reservados se administran centralmente; PR/CI comprueba colisiones.
- Códigos desconocidos siguen siendo legibles como resultado genérico y conservan `code`.
- Diagnósticos internos no exponen detalles sensibles ni simulan un error de usuario si es fallo del compilador.

## 3. Información didáctica

El renderer incluye un resumen con ubicación, labels de “movido aquí/préstamo activo/origen”, causa y siguiente paso. La ficha completa describe la regla normativa y explica alternativas con costo/efecto. Una solución nunca recomienda `clone`, `own`, `mut`, conversiones, boxing, locks ni lifetime más largo sin avisar del cambio semántico.

Los ejemplos incorrecto/correcto son versionados junto al registro/doc y se clasifican como ejecutables, rechazo esperado o conceptuales. Si dependen de API aún planificada, se etiquetan así y no se presentan como solución que compila.

## 4. Schemas JSON versionados

La compatibilidad histórica se conserva en [`schemas/vega-diagnostic-v1.schema.json`](schemas/vega-diagnostic-v1.schema.json). El contrato vigente para nuevos diagnósticos y quick fixes es [`schemas/vega-diagnostic-v2.schema.json`](schemas/vega-diagnostic-v2.schema.json), JSON Schema Draft 2020-12; v2 exige snapshot/hash, precondiciones y revalidación para cada fix. Los códigos se asignan en [`schemas/vega-diagnostic-codes-v1.json`](schemas/vega-diagnostic-codes-v1.json); no se reutilizan y su estado distingue reservas planificadas de códigos realmente emitidos. Campos top-level desconocidos se rechazan para detectar errores de spelling; extensiones van bajo `extensions`. El schema exige campos de identidad y salida, y permite spans/explicación contextual donde aplican.

Política de evolución: `schema` identifica la versión mayor; campos opcionales compatibles pueden añadirse dentro de v1 solo si consumidores ignoran campos desconocidos dentro de `extensions` (los top-level permanecen cerrados). Cambio de tipo, significado o campos obligatorios requiere v2. JSON Schema valida forma, no exactitud semántica; tests comprueban que referencias/códigos/fixes existan y sean válidos.

El schema incluye:

- `code`, `category`, `severity`, `title`, `message` y productor.
- `primary_span` con URI de archivo y rangos de línea/columna 1-based; `related_locations` con rol/label.
- `what`, `why`, `rule`, `expected`, `found`, listas permitidas/prohibidas.
- `fixes`: clasificación, explicación, consecuencia semántica, rango/text edit y si precisa confirmación.
- `documentation`: topic estable y comando offline; link externo no es requerido.
- `context`: versión Vega/idioma, backend, target y proyecto si existen.

## 5. `vega explain`

Diseño futuro offline:

```sh
vega explain VEGA-E-OWN-001
vega explain --full VEGA-E-TYPE-003
vega explain --example VEGA-E-BORROW-002
```

El CLI resolverá el code desde el registro empaquetado de la versión en uso y mostrará resumen, regla, causa, ejemplos, alternativas, restricciones, fix safety y documentación local. Un código desconocido se informa como desconocido, no se consulta a Internet ni se inventa una explicación. Se podrá ofrecer JSON para integrar IDE/agente.

## 6. Quick fixes

Aplicabilidad:

- `machine_applicable`: edición local, demostrablemente equivalente al resultado intencionado, puede aplicarse sin aprobación adicional según el cliente.
- `requires_confirmation`: edición válida con consecuencia no neutra o cambio semántico visible; explicar y confirmar.
- `manual`: orientación sin edición automática segura.
- Sin fix: declarar por qué el compilador no puede sugerir una transformación segura.

Cada fix define uno o más text edits no solapados contra una versión y hash SHA-256 del documento, texto propuesto, precondiciones evaluables, resumen, efectos y un paso de revalidación posterior. El cliente rechaza el fix si el documento cambió desde el snapshot usado para calcularlo. En el contrato v2, las precondiciones son objetos tipados y comprobables: `range_text_hash_matches`, `symbol_binding_matches`, `compiler_snapshot_matches` y `edit_ranges_do_not_overlap`; no son frases libres que el cliente deba interpretar heurísticamente. Se vuelve a ejecutar frontend/IR/gates después de editar. Que el nuevo programa compile no demuestra equivalencia con la intención original. Los fixes no eliminan avisos automáticamente ni debilitan pruebas.

## 7. Contratos JSON de máquina

Los schemas versionados adicionales se encuentran en `docs/schemas/`:

| Contrato | Schema |
|---|---|
| Resultado de `vega check` | `vega-check-result-v1.schema.json` |
| Resultado de `vega build` | `vega-build-result-v1.schema.json` |
| Consulta de capacidades | `vega-capabilities-v1.schema.json` |
| Contexto de proyecto para agentes | `vega-agent-context-v1.schema.json` |
| Símbolos y firmas | `vega-symbol-signature-v1.schema.json` |
| Resultados de pruebas | `vega-test-results-v1.schema.json` |
| Estado de pruebas formales | `vega-proof-status-v1.schema.json` |
| Resultado estructurado de tool MCP | `vega-mcp-tool-result-v1.schema.json` |
| Error de herramienta MCP | `vega-mcp-error-v1.schema.json` |
| Diagnóstico individual compatible (histórico) | `vega-diagnostic-v1.schema.json` |
| Diagnóstico con quick fixes vinculados a snapshot | `vega-diagnostic-v2.schema.json` |
| Registro de códigos | `vega-diagnostic-codes-v1.json` |

Estos contratos fijan formatos planeados; no declaran implementados comandos, LSP, MCP ni un kernel formal. El envelope de transporte MCP sigue siendo el protocolo MCP versionado por el adaptador; los schemas Vega describen su contenido estructurado.

## 8. Cobertura y pruebas futuras

Un diagnóstico público solo se considera cubierto si tiene código en el registro, fixture que lo dispara, schema válido, mensaje/salida humana, explicación offline y al menos una expectativa de span. Cada sugerencia tiene fixtures positivos y negativos que prueban el código resultante. Se detectan códigos duplicados, docs faltantes, links inválidos, `explain` ausente, JSON inválido y cambios incompatibles de schema.

Fuentes por componente: lexer/parser/names/typeck/ownership/traits/generics/monomorphization; Verified IR, Resource SSA, layouts/Drop; codegen C/ASM/Rust; toolchain/ABI/FFI; runtime; paquetes/dependencies; VFV futuro. El origen conserva phase/producer para explicar hasta dónde llegó el pipeline. Un rechazo de backend no se reetiqueta como error de tipo ni como falta de semántica del lenguaje.

## 9. SARIF y LSP

SARIF se deriva del diagnóstico canónico y mapea reglas, ubicaciones, severidad y artefactos; campos Vega extra se preservan como propiedades SARIF. No es el almacenamiento fuente ni la única interfaz. LSP publica diagnósticos como complemento de editor y los custom data preservan code/diagnostic ID; los clientes que no entiendan extensiones mantienen una ubicación/mensaje útil.

La versión SARIF interoperable y versión LSP soportada se declaran en su adaptador y CI. No se permite que un renderer LSP mantenga un mensaje distinto del CLI o cambie el código estable.
