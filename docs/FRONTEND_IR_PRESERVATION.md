# Preservación frontend → IR: estado verificado

## Alcance y nivel de garantía

Este documento distingue validación ejecutable, evidencia de tests y prueba
formal. La implementación descrita aquí es **validación por tests y relaciones
estructurales ejecutables**, no una demostración matemática de equivalencia.
La semántica formal y sus teoremas siguen pendientes según
[VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md) y
[SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md).

## Pipeline productivo observado

La ruta de compilación de una fuente se encuentra en `src/main/source.rs`:

```text
Lexer → Parser → typeck/contratos → ownership checker
  → ir_lowering::lower_for_backend
      ├─ baja cada función desde AST + TypeFacts + OwnershipFacts
      ├─ coteja su firma, expresiones y sentencias con la fuente y sus hechos
      ├─ especializa genéricos y construye Ownership CFG
      └─ entrega LoweredFrontendModule con campos privados
  → VerifiedBackendModule::lower_and_verify
      ├─ verified_ir::verify_frontend
      ├─ resource_ir::lower_and_verify
      │   └─ verifica una relación directa frontend → Resource SSA
      ├─ attach_runtime_instances + nueva verificación
      │   └─ vuelve a comprobar la relación tras adjuntar instancias
      ├─ deriva Resource Low-Level y compara con su bajada canónica
      └─ deriva y verifica planes Drop/layout
  → backend C o ASM desde el bundle inmutable
```

La vista Scalar SSA es opcional: el lowering informa explícitamente cuando la
función queda fuera de su subconjunto, y el backend conserva la ruta Resource
SSA. Un fallo del verificador Scalar SSA se propaga como error; no se convierte
silenciosamente en una vista ausente ni activa un fallback al AST.

El constructor productivo del bundle recibe `LoweredFrontendModule`; no recibe
un `FrontendModule` arbitrario. El constructor que acepta frontend crudo existe
solo bajo `cfg(test)` para fixtures que prueban verificadores y emisores. Los
campos del bundle son privados y sus accesores son inmutables. El lowering de
funciones coteja la fuente antes de que la representación pase a
monomorfización/CFG; la verificación del frontend y de Resource se repite en la
frontera del bundle.

Los generadores de programa C y ASM reciben `VerifiedBackendModule` y no
consultan el AST. La generación de cabeceras FFI es una operación separada que
todavía recibe declaraciones fuente; la ruta Rust nativa también permanece
separada y recibe el AST. Ninguna de estas rutas es un fallback semántico de C
o ASM.

## Obligaciones con comprobación ejecutable

`ir_lowering::FunctionLowerer` compara la función bajada contra su declaración
y cuerpo fuente antes de devolverla. La relación comprueba:

- Nombre/identidad de la función en esa etapa, parámetros, tipos, modos,
  mutabilidad, tipo de retorno, origen `from`, async, atributos y bounds.
- Forma y orden de sentencias, declaraciones/asignaciones, ramas, `else`,
  bucles, `for`, `match`, `break`, `continue`, retornos y retornos implícitos.
- Forma de expresiones, literales (incluidos bits de `Float`), operadores,
  nombres de símbolos/locales, llamadas, argumentos, receptores y sus modos.
- Tipo de cada expresión contra `TypeFacts`, accesos contra `OwnershipFacts` y
  tipos esperados de argumentos contra los hechos de typeck.
- Correspondencia de patrones y de las expresiones/valores referidos por el
  cuerpo fuente.

El `FrontendModule` se verifica después mediante el verificador frontend
existente. Este reconstruye el Ownership CFG desde la representación
estructurada, coteja bloques/instrucciones/terminadores y ejecuta sus
invariantes de flujo. `resource_ir::verify` comprueba Resource SSA y OwnerModel.
`resource_ir::verify_frontend_relation` establece además una relación directa
con el frontend ya verificado: coteja firmas y slots LocalId, definiciones
ValueId con tipo/acceso/operación, orden de eventos y operaciones del CFG,
terminadores, LoanId/titular/fin condicional de préstamos, obligaciones de transferencia/retorno del
OwnerModel, drops, layouts, contratos y especializaciones. La relación se
ejecuta al bajar Resource SSA y otra vez después de adjuntar las instancias de
runtime. Las instrucciones de materialización se aceptan solo cuando sus
literales, llamadas o colecciones coinciden con la expresión fuente. Esto no
vuelve a ejecutar el productor `ResourceValue::from_frontend` para fabricar un
segundo resultado con el que compararlo.

`verify_resource_bundle` rechaza un low-level que no sea exactamente el
resultado de la bajada canónica de esa Resource SSA. Esa comprobación preserva
consistencia de representación, pero no es una segunda traducción semántica
independiente.

## Matriz de preservación y estado

| Dominio fuente | Representación y obligación actual | Evidencia | Límite que permanece |
|---|---|---|---|
| Identidad/nombre de función con cuerpo | Firma frontend cotejada con su declaración fuente antes de especializar. | `ir_lowering::tests::preservation::rejects_function_signature_changed_after_lowering`; validación del pipeline. | Relación individual de cada instancia monomorfizada con su plantilla aún no demostrada. |
| Parámetros, retorno y modos | Tipo fuente convertido al tipo IR; `read`/`mut`/`own`, orden y locales de parámetro cotejados. | Verificación fuente por función y verificador frontend. | No demuestra la corrección universal de la conversión de tipos. |
| Tipos/accesos de expresiones | Cada expresión visitada se compara con `TypeFacts` y `OwnershipFacts`; el tipo esperado de cada argumento se compara con typeck. | Casos negativos de tipo, acceso y firma en `tests/preservation.rs`. | Los hechos del frontend son la autoridad; no se vuelve a demostrar typeck. |
| Operaciones y literales | Operador, constructor de expresión y literal se cotejan con el AST asociado. | `rejects_operator_changed_after_lowering` y el caso positivo. | No es prueba de que el generador C/ASM implemente correctamente cada operación. |
| Resolución local/símbolo | El cotejo fuente verifica la resolución; la relación directa conserva el `LocalId` y tipo de cada slot y cada expresión `Local`. | Prueba positiva de dos bindings con igual nombre y `LocalId` distintos; mutaciones negativas de valor/local. | `LocalId` es estable en el frontend de una compilación, no un identificador persistente entre compilaciones ni una prueba formal de resolución del AST. |
| Control de flujo estructurado | Orden, cantidad y forma de ramas, bucles, patrones y terminaciones se comparan con la fuente. El CFG persistido se compara con el builder canónico. | `rejects_source_branch_or_early_return_removed_from_frontend`; pruebas de Ownership CFG. | El builder y su verificador comparten implementación; no es una prueba independiente de ausencia de errores sistemáticos. |
| Move/read/borrow y exclusividad | Acceso por expresión cotejado con ownership; CFG verifica eventos, orden, préstamos y estados por caminos. | `rejects_ownership_access_changed_from_read_to_move`; suite ownership pipeline. | La solidez del checker respecto de la semántica operacional sigue pendiente de VFV. |
| Inicialización, movimientos parciales y Drop | Ownership CFG/OwnerModel y Resource SSA validan transiciones, ubicaciones y destrucción del subconjunto implementado. Drop plans se derivan de Resource SSA/layout. | Pruebas de movimiento parcial, reinicialización, transferencias, limpieza y rechazo de Drop ausente/duplicado. | No certifica universalmente todos los layouts, fallos de asignación, unwind, async o tipos aceptados por frontend. |
| `Option`, `Result`, `?` y `From` | `Try` y su tipo permanecen en expresiones; conversión seleccionada se representa en metadata/CFG y se valida contra firmas. | `rejects_try_propagation_when_its_checked_from_conversion_is_removed`; `lowers_try_into_explicit_propagation_edges_with_cleanup`; fixtures C/ASM. | No demuestra el teorema general de conversión/propagación ni el comportamiento de todos los errores. |
| Resource SSA y propietarios | La relación frontend→Resource SSA coteja identidad/tipos, secuencia de CFG, transferencias own relevantes, retornos/propagaciones, eventos Drop, layouts y especializaciones; además, `resource_ir::verify` valida los invariantes autocontenidos de Resource SSA y OwnerModel. `BorrowOwner` conserva LoanId y holder; `EndResourceBorrow` conserva si el fin es condicional. | `verified_backend::tests::preservation` contiene positivos y mutaciones negativas para función/valor ausente o alterado, cambio move→read, LoanId/holder/fin condicional, ruta CFG, Drop omitido/duplicado, operación extra, transferencia de llamada/retorno, layout, especialización y shadowing. | Es una relación estructural ejecutable sobre el lowering actual, no una simulación operacional universal: no prueba matemáticamente OwnerModel, ejecución de backends, fallos de asignación, unwind, async ni todas las combinaciones admitidas. |
| Resource Low-Level | Se exige igualdad estructural con `resource_ir::lower_to_low_level(resources)` y se rechazan parejas de compilaciones distintas. | `verified_backend::tests::provenance`; pruebas de mismatch para ambos emisores. | La bajada y el cotejo comparten la misma función canónica; no prueba semántica del código emitido. |
| Layouts | Layouts se verifican, Drop/layout se resuelve para el target x86-64 System V usado por el bundle. | Verificador de layouts y fixtures de ejecución por subset. | No es certificado para otros targets ni para tipos/operaciones fuera de los subsets probados. |
| C/ASM | Solo entran por el bundle verificado; cada backend aplica su propio dispatcher/rechazo de subset. | Pruebas diferenciales y gates C/ASM de CI. | Diferenciales cubren fixtures ejecutados, no todas las combinaciones ni equivalencia formal. |

## Regresiones de traducción añadidas

`src/ir_lowering/tests/preservation.rs` incluye un caso positivo y negativos que
modifican una copia del módulo bajado: tipo de expresión, firma de retorno,
rama `else`, acceso `Read` convertido a `Own`, operador, tipo esperado de
argumento, modo de argumento y conversión `From` usada por `?`. También prueba
que un parámetro `mut` admite el uso sin marcador redundante en el argumento.
El validador fuente/IR rechaza las mutaciones por la obligación concreta; el
verificador frontend rechaza la conversión retirada porque el CFG ya no
corresponde a su metadata.

`verified_backend::tests::preservation` muta Resource SSA después de producirla
y verifica que la relación la rechaza por la obligación concreta. Incluye una
prueba positiva con bindings sombra y confirma que sus `LocalId` distintos
siguen distintos en Resource SSA. La identidad genérica especializada
conserva nombre y argumentos tipados en metadata Resource y se coteja con la
función concreta presente.

Las regresiones preexistentes siguen comprobando CFG, préstamos, movimientos,
OwnerModel, Drop, layouts y parejas Resource/low-level. Ningún test o gate fue
eliminado para introducir esta validación. El workflow `ci-basic.yml` ejecuta
`cargo test --all-targets`; el agregado `quality` requiere el éxito de `basic`
y de las suites de backend, ABI, ejemplos, DX/AX y seguridad.

## Estado y obligaciones pendientes

Esta implementación no crea una semántica alternativa ni serializa las claves
de identidad efímeras de `TypeFacts`. La relación se ejecuta mientras el AST
inmutable y sus hechos siguen vivos; el bundle backend no conserva ese AST.
Tampoco introduce un hash o booleano como certificado: el wrapper se construye
solo en la ruta de lowering y las verificaciones concretas se ejecutan antes
del bundle.

Siguen pendientes, y no se consideran aprobados por esta matriz:

1. Una relación de preservación independiente entre AST y cada instancia
   monomorfizada, incluyendo funciones genéricas, `From`, layouts y Drop.
2. La relación actual conserva `LocalId` entre frontend y Resource SSA y cubre
   shadowing del subconjunto probado; una identidad fuente persistente de
   binding y una comprobación independiente del AST hasta cada especialización
   siguen pendientes.
3. Una relación de simulación operacional completa entre Ownership CFG,
   OwnerModel, Resource SSA y Resource Low-Level; la relación implementada
   coteja obligaciones y estructura, pero no demuestra todos los efectos
   dinámicos ni la semántica del código generado.
4. Pruebas negativas individuales para toda clase de mutación en cada IR,
   incluida modificación concurrente/adversarial de módulos internos. La
   API productiva hace privado el bundle y entrega referencias inmutables.
5. Prueba diferencial exhaustiva para todos los subconjuntos aceptados por
   frontend y por cada combinación de backend/target.
6. Prueba matemática de preservación. Tests, validadores estructurales,
   sanitizadores y ejecuciones diferenciales son evidencia reproducible, no
   teoremas universales.

Por lo tanto, el estado correcto es **validación ejecutable parcial y evidencia
empírica**, con formalización y varias relaciones intermedias pendientes. No se
declara equivalencia formal frontend→ejecutable ni cierre global de la
refactorización arquitectónica.
