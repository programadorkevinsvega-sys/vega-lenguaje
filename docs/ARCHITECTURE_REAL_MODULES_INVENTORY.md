# Inventario arquitectónico para módulos Rust reales

## Alcance y línea base

Este inventario corresponde a la Fase I de la misión de módulos reales. No
declara completada la refactorización ni autoriza a eliminar inclusiones,
pruebas o rutas de backend.
La misión original de alcance y aceptación se conserva en
[refacto.md](../refacto.md); esta auditoría complementa esa fuente, no la
sustituye.

| Dato | Valor observado |
|---|---|
| Rama | `feature/verified-resource-ssa-continuation` |
| HEAD inicial de la auditoría Fase I (histórico) | `ed1fcbbb030167ef4efa85a699d529b80fee8142` |
| Commit de implementación de esta continuación | `9071d2f4ec3a8d6cb21617a094a2d857b12b4ac5` |
| Medición actual | Árbol de trabajo con la continuación arquitectónica aplicada |
| Estado de publicación | Implementación publicada en PR #14, abierto y en Draft; CI push y pull request completados correctamente para el commit indicado. |

### Addendum PR #14 — ciclo de Verified IR y Resource IR

La corrección de esta continuación, iniciada desde `626bfd1ff4d20d8ff2a3e4cd3235ad747936f119`
y publicada como `9071d2f4ec3a8d6cb21617a094a2d857b12b4ac5`, elimina la dependencia
`verified_ir → resource_ir`. `verified_ir` ya no baja
Resource SSA durante su verificación frontend ni aloja la comparación
Resource SSA/low-level. `resource_ir` conserva su verificador y es propietario
de `ResourceLowLevelModule`; `verified_backend::verify_resource_bundle`
realiza la comprobación conjunta en la integración antes de los backends. La
matriz de imports de abajo refleja esa eliminación; las mediciones de censo
siguen siendo conteos estructurales de la Fase I, no certificaciones.

El censo actual encontró **466 archivos `.rs` bajo `src/` y 2 bajo
`tests/`**; 464 fuentes Rust bajo `src/` están rastreadas y las dos nuevas
fachadas de pruebas están locales. `src/main.rs` declara 34 módulos raíz
lógicos. Rust Analyzer contó 302 módulos en el crate (incluye módulos inline
y configuraciones de test); este número no equivale a rutas de archivo. No
hay rutas rastreadas bajo `examples/` ni `build.rs` en la raíz. `cargo
metadata --no-deps` confirmó un solo paquete Rust (`lenguaje`), un target
binario (`src/main.rs`) y ninguna biblioteca exportable ni workspace Cargo.

`src/main.rs` declara 34 módulos lógicos, incluidos los alias de ruta de los
backends y módulos CLI. `src/runtime.rs` tiene extensión `.rs`, pero contiene
un agregador de `#include` de C; no es un módulo Rust declarado ni se encontró
referencia Rust que lo incorpore. Debe conservarse hasta identificar cualquier
consumidor externo al crate.

## Método y límites de la evidencia

- Se usaron `git ls-files`, `cargo metadata --no-deps`, Rust Analyzer
  `analysis-stats`, y búsquedas reproducibles de rutas, `include!`,
  declaraciones de módulos, imports, visibilidad y atributos de prueba. Se
  revisaron los dispatchers y consumidores de IR/backends para clasificar
  referencias AST/frontend.
- La matriz de dependencias agrupa referencias explícitas `crate::` y
  `super::` por las 34 raíces declaradas. Incluye referencias dentro de
  `cfg(test)`, comentarios y strings; por tanto registra **candidatos
  sintácticos**, no aristas semánticas confirmadas. Los casos de producción
  confirmados se etiquetan por separado. El inventario no afirma que el
  barrido textual sustituya el análisis de dependencias de Fase IV.
- Los conteos de visibilidad e imports son censos textuales; no reemplazan la
  resolución de nombres ni determinan por sí solos si un wildcard es
  dominante. En este crate binario, `pub` tampoco crea por sí solo una API de
  biblioteca consumible desde otro crate.
- La revisión estática se ejecutó sobre el árbol de trabajo; los comandos y
  resultados de análisis/build/test disponibles se registran al final, con
  sus límites.

## Mapa de módulos y responsabilidades observadas

Los directorios enumerados son los módulos hijos actuales; las raíces se
declaran en `src/main.rs`, salvo las anotaciones `#[path]` indicadas.

| Raíz / rutas | Responsabilidad actual | Dependencias y acoplamiento relevantes | Pruebas que protegen comportamiento |
|---|---|---|---|
| `main.rs`, `main/` | Entrada de CLI, opciones, preparación del programa y despacho C/ASM/Rust. Los módulos de `main/` conservan nombres lógicos mediante `#[path]`. | `cli_source` compone frontend y bundle verificado; cada dispatcher depende de su backend. El dispatcher C tiene además una ruta de cabecera FFI desde el AST. | Pruebas de CLI y de integración en `tests/`; las rutas de backend tienen pruebas de emisión y rechazo descritas abajo. |
| `ast.rs`, `ast/`, `lexer.rs`, `lexer/`, `parser.rs`, `parser/` | Modelos de sintaxis, tokens, lexer y parser. Las raíces delegan responsabilidades a módulos hijos reales. | Parser depende de AST y lexer; los hijos del parser comparten el estado del parser mediante el módulo padre. | `src/lexer/tests.rs`, `src/parser/tests.rs`. |
| `typeck.rs`, `typeck/` | Tipos, hechos de tipos, inferencia, llamadas, patrones, genéricos, FFI y orden de análisis de programa. | Depende de AST y contratos; análisis por funciones separadas bajo `typeck/`. | `src/typeck/tests*.rs`. |
| `checker.rs`, `checker/` | API de comprobación de ownership, hechos de acceso, préstamos y flujo; su implementación y pruebas ya están declaradas como módulos Rust reales en el árbol de trabajo auditado. | Depende de AST, typeck y contratos. Los hijos de implementación usan imports explícitos; el soporte de pruebas conserva imports globales de ámbito padre. | `src/checker/tests_cases_*.rs`; 61 pruebas. |
| `contracts.rs`, `contracts/`, `ffi_toolchain.rs`, `ffi_manifest.rs`, `ffi_manifest/` | Carga de contratos externos, contexto de toolchain C y derivación/validación del manifiesto FFI. | Manifiesto depende de AST y resolución de toolchain; el parser de contratos usa AST. | `src/contracts/tests.rs`, `src/ffi_manifest/tests*.rs`. |
| `ownership_cfg.rs`, `ownership_cfg/` | Modelos CFG de ownership, builder, lowering, análisis de flujo, préstamos, liveness y verificación. | Depende de tipos/modelos de `verified_ir`; el módulo padre contiene tipos y APIs además de inclusiones de implementación y tests. | `src/ownership_cfg/tests_cases_*.rs`. |
| `owner_model.rs`, `owner_model/` | Identidades, modelos de propietarios, lowering, acciones/transiciones y verificadores. | Depende de `ownership_cfg` y `verified_ir`; `resource_ir` también consume owner models. La identidad se asigna en `owner_model/identity.rs`. | `src/owner_model/tests_cases_*.rs`. |
| `drop_glue.rs`, `drop_glue/`, `multi_function_drop.rs`, `multi_function_drop/` | Layouts, planes y ejecución de Drop; intérprete de caminos de destrucción y seguimiento de propietarios. | `drop_glue` depende de CFG, Resource SSA y Verified IR. La raíz `multi_function_drop` mantiene helpers y tests incluidos en el mismo ámbito. | `src/drop_glue/tests/`, `src/multi_function_drop/tests/`. |
| `ir.rs`, `ir/lowering/`, `ir_lowering.rs`, `ir_lowering/` | IR escalar; lowering de sentencias/expresiones; orquestación de lowering desde frontend hacia Verified IR, Resource SSA y low-level. | `ir_lowering` usa AST, typeck/checker, ownership CFG, Resource SSA, Drop y Verified IR; concentra una responsabilidad de coordinación amplia. | `src/ir/lowering/tests.rs`, `src/ir_lowering/tests_cases_*.rs`. |
| `verified_ir.rs`, `verified_ir/` | Modelos de frontend y low-level, verificadores de flujo/instrucciones, entradas de verificación y lowering escalar. | Referencia Drop, Owner Model, Ownership CFG, Resource IR y runtime semantics. Su agrupación actual forma parte del ciclo central de dependencias. | `src/verified_ir/tests/`. |
| `resource_ir.rs`, `resource_ir/`, `verified_backend.rs`, `verified_backend/` | Resource SSA, lowering/verificación, proyección low-level y bundle verificado que enlaza entradas para backends. | Resource IR depende de owner/CFG, Verified IR, Drop y runtime semantics. `VerifiedBackendModule` verifica el bundle y borra el snapshot frontend antes de exponerlo a codegen. | `src/resource_ir/tests.rs`, `src/verified_backend/tests.rs`. |
| `backends/c/scalar.rs`, `backends/c/scalar/` (`codegen`) | Generación C escalar/compatibilidad, FFI header, emisión desde SSA y despacho a Resource C. | Producción usa `generate_from_verified_backend`; el generador AST `generate` está bajo `cfg(test)`. La generación del header FFI acepta `Program`. | `src/backends/c/scalar/tests/`. |
| `backends/c/resource.rs`, `backends/c/resource/` (`resource_c_codegen`) | Validación de capacidades y emisión C de Resource SSA: layouts, Drop, ownership, valores, llamadas, colecciones y terminadores. | La entrada productiva enlazada recibe el low-level del bundle verificado. La API que acepta `FrontendModule`/Resource SSA y vuelve a bajar para verificar está restringida a tests. | `src/backends/c/resource/generated_drop_tests.rs`, `src/backends/c/scalar/tests/`. |
| `backends/asm/scalar.rs`, `backends/asm/scalar/` (`asm_codegen`) | Emisión escalar ASM, validación, ABI de registros, frames y terminadores; selecciona la ruta Resource cuando corresponde. | Depende de `asm_string_codegen` para emisión Resource y comparte `ARG_REGS` con esa ruta, lo que produce un ciclo entre ambas raíces. | `src/backends/asm/scalar/tests/`. |
| `backends/asm/resource.rs`, `backends/asm/resource/` (`asm_string_codegen`) | Plan, inventario de capacidades, runtime y emisión ASM para Resource SSA. | Depende de tipos/terminadores de Verified IR, Resource SSA y ownership; también consulta constantes del backend escalar. | `src/backends/asm/resource/capability_inventory_tests/`, `src/backends/asm/scalar/tests/`. |
| `rust_codegen.rs`, `rust_codegen/`, `rust_manifest.rs`, `rust_manifest/`, `rust_toolchain.rs` | Generación Rust nativa y build Cargo/rustc para el subconjunto FFI Rust. | Ruta nativa separada: generator y manifest reciben AST; no se debe describir como consumidor de la misma IR de C/ASM. | `src/rust_codegen/tests.rs`, `src/rust_manifest/tests.rs`, `tests/fixtures/rust-native/`. |
| `monomorphize.rs`, `monomorphize/`, `runtime_semantics.rs`, `runtime_semantics/` | Especialización y modelos de runtime para colecciones, ABI, unwind, async y monomorfización. | Monomorphize depende de Drop, Verified IR y runtime semantics. | `src/monomorphize/tests.rs`, `src/runtime_semantics/tests.rs`. |
| `dxax.rs`, `dxax/`, `mcp_server.rs` | Productores DX/AX y servidor de herramientas. | DX/AX consume AST; MCP depende de parser, typeck, checker, contratos y DX/AX. | Pruebas locales relacionadas y `tests/seguridad/validate_dxax_schemas.py`. |

## `include!`: inventario completo

El escaneo actual de `src/**/*.rs` y `tests/**/*.rs`, incluyendo los dos
módulos nuevos de tests presentes en el árbol de trabajo, encontró **169
sitios en 23 archivos**. El conteo incluye implementación y tests; cada
archivo y número de sitios se enumera aquí:

| Archivo | Sitios | Archivo | Sitios |
|---|---:|---|---:|
| `src/backends/asm/resource.rs` | 30 | `src/backends/c/resource.rs` | 9 |
| `src/drop_glue.rs` | 16 | `src/drop_glue/tests.rs` | 10 |
| `src/ffi_manifest/tests.rs` | 2 | `src/ir_lowering.rs` | 19 |
| `src/main/cli.rs` | 1 | `src/multi_function_drop.rs` | 15 |
| `src/ownership_cfg.rs` | 32 | `src/typeck/tests.rs` | 4 |
| `src/verified_ir.rs` | 13 | `src/verified_ir/flow_verifier.rs` | 1 |
| `src/verified_ir/frontend_and_flow_models.rs` | 1 | `src/verified_ir/frontend_expression_match_verifier.rs` | 1 |
| `src/verified_ir/frontend_expression_verifier.rs` | 1 | `src/verified_ir/frontend_verifier.rs` | 3 |
| `src/verified_ir/instruction_expected_type.rs` | 1 | `src/verified_ir/instruction_type_verifier.rs` | 1 |
| `src/verified_ir/low_level_models.rs` | 2 | `src/verified_ir/scalar_lowering.rs` | 1 |
| `src/verified_ir/scalar_ssa_lowerer.rs` | 2 | `src/verified_ir/tests.rs` | 3 |
| `src/verified_ir/value_instruction_support.rs` | 1 | — | — |

Los bloques de mayor superficie textual son ASM Resource (30), Ownership CFG
(32), IR lowering (19), Drop glue (26 contando sus tests), multi-function
Drop (15), Verified IR (13 en su fachada y otros 15 en submódulos) y C
Resource (9). `checker` y `owner_model` ya no tienen sitios `include!`.
Las inclusiones de tests también comparten el ámbito textual de su padre y
deben migrarse sin perder nombres, assertions ni fixtures.

`include_str!`/`include_bytes!` se usan para contenido estático, ejemplos,
fixtures, runtime y plantillas; se permiten por su propósito y no se cuentan
como `include!` de código Rust.

## `use super::*` y acoplamiento de ámbito

Se encontraron usos de `use super::*` en **170 archivos** de Rust (**170
sitios**). La búsqueda identifica todos los archivos candidatos; determinar
si es su mecanismo dominante requiere inspeccionar imports y referencias en
cada módulo, no inferirlo solo por nombre de ruta.

Los grupos de mayor prioridad para inspección en extracciones son:

- `src/backends/c/resource/`: imports de ámbito padre en módulos de emisión,
  soporte de layouts, ownership, colecciones y terminadores.
- `src/backends/c/scalar/`: imports de ámbito padre en módulos de emisión,
  tipos, llamadas, estado, FFI y helpers.
- `src/backends/asm/resource/`: imports de ámbito padre en inventario,
  runtime, planificación y validación.
- `src/parser/`: métodos hijos que usan el estado del parser del padre.
- `src/typeck/`: análisis dividido en funciones/métodos y estado del checker.
- `src/resource_ir/`, `src/drop_glue/`, `src/owner_model/` e
  `src/ownership_cfg/`: fragments con helpers, modelos y tipos del padre.

El uso de `use super::*` es intencional en ciertos módulos de extensión de un
tipo/coordinador, pero no constituye una frontera explícita. Durante cada
extracción se debe reemplazar por imports concretos y visibilidad mínima,
conservando los accesos privados compartidos que realmente sean necesarios.

Como criterio reproducible de “dominante”, se clasificó el wildcard como
**única declaración `use` del archivo**: 119 archivos cumplen ese criterio;
51 tienen el wildcard junto con uno o más imports explícitos. Es una
clasificación textual conservadora (no mide cuántos nombres aporta cada
import); todos los 170 archivos quedan enumerados abajo para revisión por
call sites.

## Dependencias entre raíces

La matriz de dependencias salientes y entrantes, los ciclos candidatos y las
direcciones de capa se presentan en las secciones 5–7 del cierre de los diez
puntos. Esa matriz es la referencia única; no se mantiene aquí un segundo
grafo con una selección distinta de referencias.

## Contratos de API y estado semántico que se debe preservar

El conteo textual actual halló, bajo `src/`, **394 declaraciones `pub`,
24 `pub(crate)` y 555 `pub(super)` en 251 archivos**.
El límite de crate es binario, por lo que la compatibilidad importante hoy es
la compatibilidad entre módulos/call sites. Antes de mover cada componente,
el diff debe registrar la firma pública y revisar referencias y tests; las
firmas siguientes son los puntos principales observados:

- `checker`: `CheckError`, `OwnershipAccess`, `OwnershipFacts`,
  `check_program_with`, `check_program_with_facts` y `check_program`.
- `typeck`: `Type`, `TypeError`, `VarKind`, `TypeFacts`, `analyze`,
  `analyze_with_contracts` y `check_types`.
- `ownership_cfg`: `LoanId`, `PlacePath`, `Projection`, `OwnershipEvent`,
  `OwnershipOperation`, `OwnershipInstruction`, `OwnershipBlock`,
  `OwnershipTerminator` y `OwnershipCfg`; conservar sus IDs, eventos, orden y
  CFG.
- `owner_model`: los modelos `OwnerId`, `OwnerIdentityKind`, `OwnerLocation`,
  `OwnerState`, `OwnerDefinition`, `OwnerValueBinding`, `OwnerOrigin`,
  `OwnerAction`, `OwnerBlock`, `OwnerFunction`, `OwnerModule` y
  `OwnerModelError`; conservar sus identidades y APIs de lower/verify.
- `verified_ir`: modelos de IDs, tipos, módulos, bloques, funciones,
  instrucciones, layouts y diagnósticos; APIs `verify`, `verify_frontend`,
  `verify_with_target` y `lower_scalar_frontend`.
- `resource_ir`: `lower_and_verify`, sus modelos de Resource SSA, operaciones,
  metadatos y verificador; conservar los IDs/OwnerIds enlazados.
- `verified_backend`: `VerifiedBackendModule::lower_and_verify` acepta el
  `LoweredFrontendModule` de `ir_lowering::lower_for_backend`; los accesores
  exponen `scalar_ssa`, `resources`, `resource_low_level` y `drop_plans`, sin
  conservar el frontend. `verify_resource_bundle` valida la compatibilidad
  Resource SSA/low-level.
- `drop_glue`: layouts, `DropGluePlan`, ejecución/validación de paths y los
  constructores de planes consumidos por las rutas de backend.
- C/ASM: preservar `generate_from_verified_backend` y el dispatcher hacia el
  subset Resource/low-level; ASM conserva además su target x86-64 Linux/System V.
- Rust nativo: conservar `rust_codegen::generate` y APIs de manifiesto/build,
  sin convertir esta ruta separada en una supuesta generación desde la IR C/ASM.

Los privados compartidos más importantes son el estado de checker/parser/typeck,
los helpers y modelos usados por los fragments de ownership/IR, el estado del
emisor C, los registros/ABI de ASM y los modelos de layouts/Drop. Las
inclusiones textuales dan visibilidad de ámbito compartido a definiciones que
no tienen API formal; al reemplazarlas hay que explicitar imports y ajustar
visibilidad, no duplicar los tipos.

## AST/frontend y puntos de lógica paralela entre backends

- **C escalar:** el CLI de producción llama a
  `codegen::generate_from_verified_backend`. El generador AST
  `codegen::generate` es de tests; `generate_ffi_header(&Program)` es la ruta
  de producción que conserva una entrada AST para producir el header FFI.
- **C Resource:** la ruta productiva emite desde la instancia Resource/low-level
  enlazada en `VerifiedBackendModule`. Las entradas que reciben
  `FrontendModule` y reconstruyen/validan Resource SSA están protegidas por
  `cfg(test)`.
- **ASM:** el dispatcher productivo recibe `VerifiedBackendModule`; las
  rutinas escalar y Resource son diferentes subsets y no comparten hoy un
  único lowering completo.
- **Rust nativo:** `rust_codegen::generate(&Program)` y el manifiesto Rust
  usan AST. Es una ruta Cargo/rustc independiente y no debe afirmarse que
  consume el mismo low-level IR de C/ASM.
- **Decisiones de soporte duplicadas:** C Resource tiene
  `support_error`/`support_error.rs`; ASM Resource tiene clasificadores para
  instrucciones, valores, terminadores y tipos junto con su inventario de
  capacidades y validación. Ambos emiten subsets del mismo dominio de Resource
  IR, pero los límites por backend difieren. Se deben comparar caso a caso;
  no se debe sustituir por una declaración de paridad general.
- **Ownership y Drop en salida:** los emitters C y ASM traducen por separado
  instrucciones Resource, movimientos, terminadores y planes Drop a
  representaciones de máquina. El contrato verificado y los planes son la
  fuente común; cada lowering por target necesita fixtures diferenciales y
  negativos del subset no soportado.

## Pruebas protectoras identificadas

El censo actual encontró **385 atributos `#[test]`** bajo `src/` y `tests/`.
La atribución por raíz declara qué módulos tienen pruebas unitarias
colocalizadas; cero indica que no se encontró `#[test]` bajo esa raíz, no que
carezca de cobertura externa.

| Raíz | `#[test]` | Raíz | `#[test]` |
|---|---:|---|---:|
| `asm_codegen` | 15 | `asm_string_codegen` | 6 |
| `ast` | 0 | `checker` | 61 |
| `codegen` | 38 | `contracts` | 3 |
| `drop_glue` | 25 | `dxax` | 0 |
| `ffi_manifest` | 19 | `ffi_toolchain` | 3 |
| `ir` | 3 | `ir_lowering` | 30 |
| `lexer` | 12 | `mcp_server` | 0 |
| `monomorphize` | 2 | `multi_function_drop` | 9 |
| `owner_model` | 19 | `ownership_cfg` | 23 |
| `parser` | 19 | `resource_c_codegen` | 2 |
| `resource_ir` | 7 | `runtime_semantics` | 10 |
| `rust_codegen` | 9 | `rust_manifest` | 5 |
| `rust_toolchain` | 3 | `typeck` | 32 |
| `verified_backend` | 13 | `verified_ir` | 17 |
| `cli_asm_backend` | 0 | `cli_c_backend` | 0 |
| `cli_options` | 0 | `cli_runner` | 0 |
| `cli_rust_backend` | 0 | `cli_source` | 0 |

La cobertura de integración/seguridad incluye `tests/seguridad/positivos`,
`negativos`, `regresiones`, `runtime`, `ffi`, `concurrencia`, oráculos de
ownership, auditorías de backend, replay y fuzz diferencial; también se
referencian ejemplos desde tests vía `include_str!`. No mover, eliminar,
debilitar ni actualizar snapshots/expected como efecto colateral de una
extracción.

La conversión de `owner_model` a módulos reales ya eliminó sus `include!` y
`use super::*`; la fachada conserva las APIs y distribuye el código entre
modelo, identidad, helpers, lowering, transiciones y verificación. Sus 19
atributos `#[test]` quedan en módulos de pruebas separados con imports
explícitos. Esto cierra la conversión de fragmentos de este componente, no la
Fase II completa.

## Cierre de los diez puntos de Fase I

Este cierre describe el árbol de trabajo medido el `2026-12-29T19:36:10-05:00`
en la rama y HEAD indicados arriba. No implica que los cambios locales
enumerados en el alcance sean parte de HEAD.

### 1. Módulos Rust y rutas completas

`src/main.rs` declara 34 módulos raíz lógicos, incluidos los alias `#[path]`
de backend y CLI. Rust Analyzer 1.100.1 analizó el crate actual y reportó
302 módulos, 3.056 declaraciones, 3.037 cuerpos, 4.008 firmas, 291 ADTs,
70 constantes y 785 variantes. El conteo incluye módulos inline y
configuraciones de test, no equivale al número de archivos. Hay 466 archivos
`.rs` presentes bajo `src` y 2 bajo `tests`; los módulos raíz son:

```text
asm_codegen          = src/backends/asm/scalar.rs
asm_string_codegen   = src/backends/asm/resource.rs
ast                  = src/ast.rs
checker              = src/checker.rs
codegen              = src/backends/c/scalar.rs
contracts            = src/contracts.rs
drop_glue            = src/drop_glue.rs
dxax                 = src/dxax.rs
ffi_manifest         = src/ffi_manifest.rs
ffi_toolchain        = src/ffi_toolchain.rs
ir                   = src/ir.rs                     [cfg(test)]
ir_lowering          = src/ir_lowering.rs
lexer                = src/lexer.rs
mcp_server           = src/mcp_server.rs
monomorphize         = src/monomorphize.rs
multi_function_drop  = src/multi_function_drop.rs
owner_model          = src/owner_model.rs
ownership_cfg        = src/ownership_cfg.rs
parser               = src/parser.rs
resource_c_codegen   = src/backends/c/resource.rs
resource_ir          = src/resource_ir.rs
runtime_semantics    = src/runtime_semantics.rs
rust_codegen         = src/rust_codegen.rs
rust_manifest        = src/rust_manifest.rs
rust_toolchain       = src/rust_toolchain.rs
typeck               = src/typeck.rs
verified_backend     = src/verified_backend.rs
verified_ir          = src/verified_ir.rs
cli_asm_backend      = src/main/asm_backend.rs
cli_c_backend        = src/main/c_backend.rs
cli_options          = src/main/options.rs
cli_runner           = src/main/cli.rs
cli_rust_backend     = src/main/rust_backend.rs
cli_source           = src/main/source.rs
```

Los hijos reales están organizados en los directorios descritos en el mapa de
módulos y en [ARCHITECTURE.md](ARCHITECTURE.md). El analizador confirma el
árbol completo del crate; la lista de 34 raíces proporciona sus rutas de
entrada y la sección de `use super::*` lista individualmente todos los
módulos que requieren especial atención de acoplamiento. Los 468 archivos no
son 468 módulos: también hay fragments incluidos, tests y fuentes no
declaradas como módulos. `src/runtime.rs` sigue siendo un agregador de
`#include` C, no un módulo Rust.

### 2. Inclusiones textuales actuales

La búsqueda de `include!(` bajo `src/` y `tests/` encontró **169 sitios en 23
archivos**. La lista completa y los conteos por ruta aparecen en la tabla de
`include!` al inicio del documento; no se cuentan `include_str!`,
`include_bytes!` ni `#include` de C.

### 3. Imports globales `use super::*`

El barrido actual encontró **170 archivos** con ese import. La ruta no basta
para decidir si su uso es productivo o de tests; los archivos que contienen
bloques `#[cfg(test)]` se mantienen identificados como candidatos hasta
inspeccionar su contexto de compilación. Se registra cada ruta para no omitir
módulos pequeños. `checker` conserva wildcard imports solo en módulos de
prueba; sus hijos productivos usan imports explícitos. `owner_model` ya no
tiene usos de `use super::*`.

Inventario exacto, agrupado por directorio (cada nombre corresponde a un
archivo `.rs` bajo `src/`):

```text
backends/asm/resource:
  capability_inventory.rs, module_plan.rs, runtime.rs, validation.rs
backends/asm/resource/capability_inventory_tests:
  instruction_matrix.rs, supported_cases.rs, symbol_and_type.rs,
  unsupported_values.rs
backends/asm/resource:
  capability_inventory_tests.rs
backends/asm/scalar:
  tests.rs, tests/dispatch.rs, tests/owner_parity.rs, tests/rejections.rs,
  tests/resource_maps.rs, tests/scalar_ssa.rs, tests/specialized_maps.rs
backends/c/resource:
  allocation_instructions.rs, api.rs, binary_expression.rs,
  call_expression.rs, direct_call.rs, expression_dispatch.rs,
  external_call.rs, field_expression.rs, for_next_terminator.rs,
  function_emit.rs, function_emitter_new.rs, generated_drop_tests.rs,
  index_expression.rs, instruction_emitter.rs, layout_declarations.rs,
  layout_drop.rs, list_helpers.rs, list_methods.rs, list_mutation.rs,
  local_expression.rs, map_insert.rs, map_method_support.rs,
  map_mutation.rs, map_read.rs, match_terminator.rs, method_call.rs,
  method_call_support.rs, named_call_support.rs, net_owner_methods.rs,
  option_i64_match.rs, option_map_helpers.rs, option_result_methods.rs,
  owner_construction.rs, owner_drop_assign.rs, owner_moves.rs,
  owner_reads.rs, ownership_runtime.rs, pattern_assignment.rs,
  platform_calls.rs, propagate_terminator.rs, return_terminator.rs,
  runtime_helpers.rs, shared_helpers.rs, support_context.rs,
  support_error.rs, try_terminator.rs, type_support.rs, value_access.rs,
  value_expressions.rs, value_support.rs
backends/c/scalar:
  api.rs, builtins.rs, calls.rs, constructors.rs, container_helpers.rs,
  drop_glue.rs, drop_layout.rs, drop_rewrite.rs, expression_places.rs,
  expressions.rs, ffi_header.rs, function_emission.rs,
  function_signatures.rs, generic_calls.rs, generic_types.rs,
  match_patterns.rs, method_collections.rs, method_handle.rs,
  method_nominal.rs, method_results.rs, model.rs, output_helpers.rs,
  place_dispatch.rs, program_run.rs, resource_module.rs, scalar_ssa.rs,
  scope_management.rs, standard_library.rs, statements.rs, state.rs,
  type_layout.rs, type_semantics.rs, utilities.rs, value_ownership.rs,
  verified_scalar_functions.rs, verified_scalar_instruction.rs,
  tests.rs, tests/backend.rs, tests/collections.rs, tests/core.rs,
  tests/io_ffi.rs, tests/runtime_ids.rs
checker:
  tests.rs, tests_cases_calls_views.rs, tests_cases_flow.rs,
  tests_cases_partial_moves.rs, tests_cases_paths.rs, tests_support.rs
contracts:
  tests.rs
drop_glue:
  layout_verifier.rs, tests.rs, verified_path.rs
ffi_manifest:
  manifest_validation.rs, operations.rs, tests.rs
ffi_toolchain.rs
ir:
  lowering.rs, lowering/expressions.rs, lowering/statements.rs
ir_lowering.rs
lexer:
  tests.rs
monomorphize:
  specialization.rs, tests.rs
multi_function_drop.rs
ownership_cfg:
  tests_support.rs
parser:
  expressions.rs, extern_items.rs, items.rs, nominal_types.rs, patterns.rs,
  signatures.rs, statements.rs, tests.rs
resource_ir:
  lowering.rs, lowering/metadata.rs, low_level.rs, support.rs, tests.rs,
  verification.rs, verification/container_instructions.rs,
  verification/owner_instructions.rs, verification/typed_instructions.rs,
  verification/value_ids.rs
runtime_semantics:
  tests.rs
rust_codegen:
  tests.rs
rust_toolchain.rs
typeck:
  calls.rs, expressions.rs, facts.rs, ffi.rs, functions.rs, generics.rs,
  helpers.rs, inference.rs, methods.rs, patterns.rs, program_checks.rs,
  program.rs, registration.rs, state.rs, tests.rs, unification.rs
verified_backend:
  tests.rs
verified_ir:
  tests.rs
```

### 4. Responsabilidades mezcladas y límite propuesto

| Ruta | Responsabilidades actuales que se separan | Límite propuesto; extracción que debe conservarse |
|---|---|---|
| `src/main.rs`, `src/main/` | Registro de módulos, arranque, diagnóstico/JSON, lectura de fuente y dispatch. | `main.rs` conserva solo arranque; opciones, parsing de CLI, frontend y cada backend permanecen en sus módulos de `main/`. |
| `src/typeck.rs`, `src/typeck/` | Estado/facts, registro, inferencia, FFI, calls, patrones y coordinación de fases. | Facade de modelos/API y coordinator pequeño; estados, inferencia y validaciones por responsabilidad. Mantener el orden de análisis y los 32 tests históricos/actuales de typeck. |
| `src/ir_lowering.rs`, `src/ir_lowering/` | Coordinator AST→frontend verificado, origen, metadata/layout, funciones y pruebas. | Mantener solo coordinación y API; separar declaración, layout, hechos de ownership, expresión y terminadores. No saltar los gates ni cambiar la IR. |
| `src/verified_ir.rs`, `src/verified_ir/` | Modelos, verificadores de frontend/CFG/instrucciones, lowering escalar y tests aún mezclados por includes. | Facade/reexports y verificadores/modelos separados; preservar verificadores independientes y 17 regresiones. |
| `src/ownership_cfg.rs`, `src/ownership_cfg/` | Modelo CFG, builder, flujo, loans, liveness, verifier y tests por includes. | Separar modelo público, builder, transferencias, análisis/verificación; preservar eventos, orden y las 23 pruebas. |
| `src/owner_model.rs`, `src/owner_model/` | Modelo, identidades, lowering, acciones/transiciones, verificadores y tests están conectados como módulos reales; la fachada reexporta la API. | La extracción de fragments ya está cerrada; mantener un único contrato OwnerModel, imports explícitos y las 19 pruebas existentes. |
| `src/resource_ir.rs`, `src/resource_ir/` | Modelos, lowering, llamadas/contenedores, verificación y proyección low-level. | Facade que expone el Resource SSA verificado; lowering y verificación permanecen separados y no reconstruyen hechos frontend/backend. |
| `src/drop_glue.rs`, `src/drop_glue/`, `src/multi_function_drop.rs` | Layout, generación de planes, probe C, runtime de pruebas y ejecución de caminos. | Separar layouts, Drop plans, runtime model y ejecución; el mismo plan verificado debe llegar a ambos backends. |
| `src/backends/c/scalar.rs`, `src/backends/c/resource.rs` | API escalar/Resource, runtime, FFI, ownership, tipos, operaciones y terminadores. | Facades finas por backend; C recibe el bundle verificado, con única ruta AST FFI-header preservada explícitamente. |
| `src/backends/asm/scalar.rs`, `src/backends/asm/resource.rs` | Dispatcher escalar/Resource, ABI/registers, frames, soporte y emisión. | Separar perfil ABI/registro común de dispatch para romper la dependencia cíclica; conservar subsets y rechazos exactos por target. |
| `src/parser.rs`, `src/typeck.rs`, `src/checker.rs` | Coordinadores frontend con estado compartido entre unidades. | Preservar el pipeline compartido y hacer explícitas las dependencias/visibilidad entre hijos; no duplicar reglas semánticas. |
| `src/runtime_c/`, `src/backends/asm/resource/runtime/` | Fragmentos ordenados que componen runtime C y ASM. | Recursos estáticos/plantillas con composición estable; no convertirlos en lowering ni cambiar bytes/orden sin fixtures. |

Las rutas no enumeradas en esta tabla se cubren por sus límites de dominio en
el mapa de módulos: AST, lexer/parser, contracts/FFI, DX/AX/MCP,
monomorphización/runtime semantics, toolchains Rust y CLI. No se recomienda
extraer un módulo pequeño solo por su tamaño: su relación entrante/saliente,
visibilidad, categoría de test y responsabilidad quedan registradas en las
matrices de este documento.

### 5–7. Dependencias, direcciones inversas y ciclos

La matriz agrupa menciones explícitas `crate::root::...` y `super::root::...`
por los 34 módulos raíz; incluye tests inline, comentarios y strings. Es una
lista completa de **candidatos sintácticos** del método usado, no una
afirmación de que cada mención sea un import efectivo o una arista productiva.
Cada fila muestra, por separado, dependencias salientes y entrantes. Se
incluyen los nodos sin aristas para que la cobertura sea verificable.

| Raíz | Salientes candidatas | Entrantes candidatas |
|---|---|---|
| `asm_codegen` | `asm_string_codegen`, `checker`, `codegen`, `drop_glue`, `ir_lowering`, `ownership_cfg`, `resource_ir`, `typeck`, `verified_backend`, `verified_ir` | `asm_string_codegen`, `cli_asm_backend`, `codegen`, `ir_lowering`, `verified_backend` |
| `asm_string_codegen` | `asm_codegen`, `checker`, `contracts`, `drop_glue`, `ir_lowering`, `lexer`, `owner_model`, `ownership_cfg`, `parser`, `resource_ir`, `typeck`, `verified_ir` | `asm_codegen` |
| `ast` | — | `checker`, `cli_rust_backend`, `cli_source`, `codegen`, `contracts`, `dxax`, `ffi_manifest`, `ir`, `ir_lowering`, `parser`, `rust_codegen`, `rust_manifest`, `typeck` |
| `checker` | `ast`, `contracts`, `lexer`, `parser`, `typeck` | `asm_codegen`, `asm_string_codegen`, `cli_source`, `codegen`, `ir_lowering`, `mcp_server`, `resource_c_codegen` |
| `codegen` | `asm_codegen`, `ast`, `checker`, `drop_glue`, `ffi_manifest`, `ir_lowering`, `lexer`, `owner_model`, `parser`, `resource_c_codegen`, `resource_ir`, `typeck`, `verified_backend`, `verified_ir` | `asm_codegen`, `cli_c_backend`, `ir_lowering`, `rust_codegen`, `verified_backend` |
| `contracts` | `ast` | `asm_string_codegen`, `checker`, `mcp_server`, `typeck` |
| `drop_glue` | `ownership_cfg`, `resource_ir`, `verified_ir` | `asm_codegen`, `asm_string_codegen`, `codegen`, `ir_lowering`, `monomorphize`, `multi_function_drop`, `resource_ir`, `verified_backend`, `verified_ir` |
| `dxax` | `ast` | `cli_asm_backend`, `cli_c_backend`, `cli_runner`, `cli_rust_backend`, `cli_source`, `mcp_server` |
| `ffi_manifest` | `ast`, `ffi_toolchain`, `lexer`, `parser` | `codegen`, `ir_lowering` |
| `ffi_toolchain` | — | `cli_asm_backend`, `cli_c_backend`, `ffi_manifest` |
| `ir` | `ast` | — |
| `ir_lowering` | `asm_codegen`, `ast`, `checker`, `codegen`, `drop_glue`, `ffi_manifest`, `lexer`, `monomorphize`, `owner_model`, `ownership_cfg`, `parser`, `resource_c_codegen`, `resource_ir`, `runtime_semantics`, `typeck`, `verified_ir` | `asm_codegen`, `asm_string_codegen`, `cli_source`, `codegen`, `resource_c_codegen`, `verified_backend` |
| `lexer` | — | `asm_string_codegen`, `checker`, `cli_source`, `codegen`, `ffi_manifest`, `ir_lowering`, `mcp_server`, `parser`, `resource_c_codegen`, `rust_manifest`, `typeck` |
| `mcp_server` | `checker`, `contracts`, `dxax`, `lexer`, `parser`, `typeck` | `cli_runner` |
| `monomorphize` | `drop_glue`, `ownership_cfg`, `runtime_semantics`, `verified_ir` | `ir_lowering` |
| `multi_function_drop` | `drop_glue`, `ownership_cfg`, `verified_ir` | — |
| `owner_model` | `ownership_cfg`, `verified_ir` | `asm_string_codegen`, `codegen`, `ir_lowering`, `resource_c_codegen`, `resource_ir`, `verified_ir` |
| `ownership_cfg` | `verified_ir` | `asm_codegen`, `asm_string_codegen`, `drop_glue`, `ir_lowering`, `monomorphize`, `multi_function_drop`, `owner_model`, `resource_c_codegen`, `resource_ir`, `verified_ir` |
| `parser` | `ast`, `lexer` | `asm_string_codegen`, `checker`, `cli_source`, `codegen`, `ffi_manifest`, `ir_lowering`, `mcp_server`, `resource_c_codegen`, `rust_manifest`, `typeck` |
| `resource_c_codegen` | `checker`, `ir_lowering`, `lexer`, `owner_model`, `ownership_cfg`, `parser`, `resource_ir`, `typeck`, `verified_ir` | `codegen`, `ir_lowering`, `verified_backend` |
| `resource_ir` | `drop_glue`, `owner_model`, `ownership_cfg`, `runtime_semantics`, `verified_ir` | `asm_codegen`, `asm_string_codegen`, `codegen`, `drop_glue`, `ir_lowering`, `resource_c_codegen`, `verified_backend` |
| `runtime_semantics` | — | `ir_lowering`, `monomorphize`, `resource_ir`, `verified_ir` |
| `rust_codegen` | `ast`, `codegen` | `cli_rust_backend` |
| `rust_manifest` | `ast`, `lexer`, `parser`, `rust_toolchain` | `cli_rust_backend` |
| `rust_toolchain` | — | `cli_runner`, `cli_rust_backend`, `rust_manifest` |
| `typeck` | `ast`, `contracts`, `lexer`, `parser` | `asm_codegen`, `asm_string_codegen`, `checker`, `cli_source`, `codegen`, `ir_lowering`, `mcp_server`, `resource_c_codegen` |
| `verified_backend` | `asm_codegen`, `codegen`, `drop_glue`, `ir_lowering`, `resource_c_codegen`, `resource_ir`, `verified_ir` | `asm_codegen`, `cli_source`, `codegen` |
| `verified_ir` | `drop_glue`, `owner_model`, `ownership_cfg`, `runtime_semantics` | `asm_codegen`, `asm_string_codegen`, `codegen`, `drop_glue`, `ir_lowering`, `monomorphize`, `multi_function_drop`, `owner_model`, `ownership_cfg`, `resource_c_codegen`, `resource_ir`, `verified_backend` |
| `cli_asm_backend` | `asm_codegen`, `cli_options`, `cli_source`, `dxax`, `ffi_toolchain` | `cli_source` |
| `cli_c_backend` | `cli_options`, `cli_source`, `codegen`, `dxax`, `ffi_toolchain` | `cli_source` |
| `cli_options` | — | `cli_asm_backend`, `cli_c_backend`, `cli_runner`, `cli_rust_backend`, `cli_source` |
| `cli_runner` | `cli_options`, `cli_source`, `dxax`, `mcp_server`, `rust_toolchain` | — |
| `cli_rust_backend` | `ast`, `cli_options`, `cli_source`, `dxax`, `rust_codegen`, `rust_manifest`, `rust_toolchain` | `cli_source` |
| `cli_source` | `ast`, `checker`, `cli_asm_backend`, `cli_c_backend`, `cli_options`, `cli_rust_backend`, `dxax`, `ir_lowering`, `lexer`, `parser`, `typeck`, `verified_backend` | `cli_asm_backend`, `cli_c_backend`, `cli_runner`, `cli_rust_backend` |

El cálculo de componentes fuertemente conexos sobre esta matriz produce tres
grupos candidatos: (1) `drop_glue`, `owner_model`, `ownership_cfg`,
`resource_ir`, `verified_ir`; (2) `asm_codegen`, `asm_string_codegen`,
`codegen`, `ir_lowering`, `resource_c_codegen`, `verified_backend`; y (3)
`cli_asm_backend`, `cli_c_backend`, `cli_rust_backend`, `cli_source`.
**Ciclo de producción confirmado:** `asm_codegen` delega la emisión Resource
en `asm_string_codegen`, mientras el emisor Resource usa `ARG_REGS` de
`asm_codegen`. Los otros grupos son candidatos del análisis textual y deben
separarse en tests y producción antes de llamarlos ciclos productivos.

Direcciones hacia frontend/capas altas que requieren mantener explícitas:

- `cli_source` y `ir_lowering` reciben AST/facts como coordinadores del
  pipeline; esa dependencia es parte del frontend, no una API de backend.
- `typeck`, `checker`, `parser`, DX/AX y MCP operan sobre AST por su
  responsabilidad declarada; no deben moverse detrás de los backends.
- El C/ASM productivo recibe `VerifiedBackendModule`/Resource low-level. Las
  referencias de esos backends a checker/AST halladas en pruebas no son una
  ruta productiva.
- El C FFI-header conserva una entrada `Program` como salida de interfaz FFI;
  debe permanecer separada de la emisión de programa verificado.
- `rust_codegen` y `rust_manifest` consumen AST para su ruta Rust/Cargo nativa
  independiente, explícitamente fuera del IR común C/ASM.
- `verified_backend` construye/verifica el bundle enlazado; no conserva un
  snapshot `FrontendModule` para que un backend vuelva a consultarlo.

### 8. API y estado privado que se preservan

En el árbol actual, el scan de `src/**/*.rs` encuentra **394 ítems `pub`,
24 `pub(crate)` y 555 `pub(super)` en 251 archivos**. El conteo distingue
visibilidad de crate y de módulos hermanos; `pub(super)` no es una API pública
de consumidor, pero identifica estado privado compartido entre hermanos.
Las superficies públicas de coordinación que deben permanecer estables son:

| Componente | API/modelos que deben conservarse | Estado privado compartido que no se debe duplicar |
|---|---|---|
| AST, lexer, parser | `Program`, `Item`, nodos de expresión/statement, `Token`, `Lexer`, `Parser` y API `parse_program`. | Cursor/estado de parser, helpers de construcción AST y posiciones/indentación. |
| Typeck/checker | `Type`, `TypeFacts`, `analyze*`, `CheckError`, `OwnershipAccess`, `OwnershipFacts`, `check_program*`. | Estado del checker, hechos por identidad Expr, `Env`, `Loan`, `FnSig`, `PlacePath`, análisis liveness. |
| Ownership CFG/Owner Model | `LoanId`, `PlacePath`, eventos/operaciones/instrucciones/terminadores/CFG; `OwnerId`, estados, bindings, acciones, funciones y módulos; API lower/verify. | Estado de construcción, IDs, transferencias, joins y helpers de flujo compartidos por lowering/verifier. |
| IR verificada/Resource/Bundle | modelos/IDs/layouts, `verify*`, `lower_scalar_frontend`/`lower_scalar_frontend_if_applicable`, `lower_for_backend`, `lower_and_verify`, `VerifiedBackendModule::lower_and_verify` y sus accesores. | cotejo fuente/función, contratos de verificación, asignaciones OwnerId, links a Drop plans y conversión a low-level. |
| Drop y runtime semantics | layouts, `DropGluePlan`, consultas/builders, ejecución/verificación de paths y modelos de lifecycle. | layout model, cálculo recursivo, Drop steps, estado de ejecución y teardown. |
| C/ASM/Rust backends | API verified emitters, rechazo de capabilities, FFI header separado; ASM x86-64 Linux/System V; `rust_codegen::generate`/manifest/build. | `FunctionEmitter`, ownership state, ABI registers/stack slots, layouts y helpers de operación. |
| DX/AX/CLI/MCP | productores JSON de CLI, capacidades, diagnósticos/símbolos; entrypoints y request handlers MCP. | schema IDs, serializers, CLI config y adapters de protocolo. |

La lista reproducible de declaraciones con visibilidad es el conjunto
capturado al contar líneas de `src/**/*.rs` que declaran `pub`, `pub(crate)` o
`pub(super)` seguido de función, tipo, constante, módulo o reexport; el control
de una extracción debe conservar esas firmas y revisar referencias/
definiciones con Rust Analyzer. Los símbolos privados
compartidos se identifican por `pub(super)`/`pub(crate)`, por las rutas
`use super::*` de arriba y por los fragments `include!` de la tabla: esa es la
lista de visibilidad que puede requerir ampliación/reexport al convertir el
ámbito textual. No se deben convertir esos privados en `pub` de crate salvo
necesidad probada por un consumidor.

### 9. AST/frontend consumido por módulos posteriores

| Ruta/consumidor | Entrada frontend actual | Evaluación de arquitectura |
|---|---|---|
| `typeck`, `checker`, `ir_lowering` | AST más hechos/facts del frontend. | Es su función. `ir_lowering` es la frontera que produce representaciones verificadas; no se debe eliminar typeck/ownership antes de ella. |
| `cli_source`, DX/AX, MCP | AST, tokens, diagnósticos y hechos del frontend. | Orquestación y herramientas de desarrollo; no son consumidores de backend. |
| C scalar / `codegen` | Ruta verificada productiva; AST legacy generator limitado a `cfg(test)`; `Program` para FFI-header. | Excepción delimitada: no permitir que el generador de programa salte IR/verificación. |
| C Resource y ASM scalar/Resource | Bundle verificado y Resource low-level en producción. | No volver a consultar AST/frontend. Las referencias AST/checker de sus fixtures son test-only. |
| `rust_codegen`, `rust_manifest` | AST directo en la ruta nativa Cargo/rustc. | Excepción arquitectónica intencional y separada; no describir como lowering C/ASM ni forzar una IR común inexistente. |
| `resource_ir`, `verified_backend` | Resource SSA/autoverificación y bundle; sin snapshot frontend en los consumidores. | Mantener módulos autocontenidos y verificación desde metadata/modelos propios. |

### 10. Decisiones semánticas paralelas en C y ASM

| Decisión común | C | ASM | Fuente/estado del contrato |
|---|---|---|---|
| Admisión o rechazo de operaciones | `backends/c/resource/support_error.rs`, checks de tipo/layout, dispatch scalar/Resource. | `backends/asm/resource/capability_inventory.rs`, `validation.rs` y clasificador scalar. | Recursos de verificación comunes; los subconjuntos no son idénticos y cada rechazo debe conservar fixture negativo. |
| Lowering de operaciones, colecciones y calls | módulos Resource C para owner, List/Map, Option/Result, llamadas y expresiones. | `function_emitter/` para ownership, collections, expressions, ABI args y calls. | Resource SSA/low-level verificados. No inferir paridad por mismo nombre de operación. |
| Control de flujo | ForNext, Match, Try, Propagate, Return en terminadores C Resource. | Terminadores ASM homólogos por variante. | Terminadores verificados; fixtures diferenciales y negativos por target. |
| Layout y destrucción | layouts C, Drop glue y runtime C. | layouts/frame/Drop ASM y runtime assembly/templates. | Metadata, layouts y planes Drop del bundle; representación y target difieren. |
| ABI, símbolos y stack/registers | C compiler y contexto `ffi_toolchain`. | perfil x86-64 Linux/System V, `ARG_REGS`, frame layout y símbolo. | El único ciclo productivo localizado es que el recurso ASM obtiene `ARG_REGS` desde el scalar; extraer el contrato ABI es necesario para desacoplar, no para cambiar semántica. |
| Scalar/Resource dispatch | façade C deriva a rutas scalar o Resource. | façade ASM deriva a rutas scalar o Resource. | Las dos rutas son subsets diferentes; no hay lowering único completo ni promesa de paridad total. |

## Evidencia reproducible y criterio de cierre

El censo actual se respalda con:

- `git ls-files 'src/**/*.rs' 'src/*.rs' 'tests/**/*.rs' 'tests/*.rs'`: 464
  archivos `.rs` rastreados; hay 466 bajo `src/` y 2 bajo `tests/` en el árbol
  de trabajo.
- `rust-analyzer analysis-stats . --parallel`: 302 módulos, 3.056
  declaraciones, 3.037 cuerpos, 4.008 firmas, 291 ADTs, 70 constantes y 785
  variantes; 468 item trees. Reportó dos cuerpos MIR fallidos y permisos
  denegados para perf counters; no reportó fallos de layouts.
- Escaneos reproducibles de `include!(`: 169 sitios/23 archivos;
  `use super::*`: 170 archivos; pruebas: 385 atributos; visibilidades bajo
  `src/`: 394 `pub`, 24 `pub(crate)` y 555 `pub(super)`.
- `cargo test --all-targets`: **385 aprobadas, 0 fallidas**; `cargo fmt
  --all -- --check`, `cargo check --all-targets`, `cargo clippy
  --all-targets --all-features -- -D warnings`, `cargo build --verbose` y
  `python3 tests/architecture/test_source_line_limit.py` también terminaron
  correctamente en la validación registrada para este árbol. Estos comandos
  no se volvieron a ejecutar durante la actualización documental.
- `git diff --check`: correcto tras la actualización de este inventario.

Los diez requisitos de inventario tienen ahora un resultado y evidencia en
las secciones numeradas. “Cerrada” significa que el inventario está cubierto
para el árbol local con los métodos reproducibles arriba; **no** significa que
los ciclos ya estén extraídos, que los backends sean equivalentes, que el
frontend→backend esté formalmente demostrado ni que la Fase II/IV esté
completada. Para avanzar, la matriz de responsabilidades, dependencias,
visibilidad y pruebas de este documento es el checklist por componente; no se
pospone otra categoría de Fase I ni se descarta un archivo pequeño por tamaño.
