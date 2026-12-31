# IR intermedia verificada de Vega — especificación v0

> Estado: el modelo/verificador low-level CFG/SSA está implementado en `src/verified_ir.rs`; las rutas escalares y Resource mantienen subconjuntos y dispatch específicos por backend. La ruta productiva usa `ir_lowering::lower_for_backend`, que coteja cada función con su AST y `TypeFacts`/`OwnershipFacts` y entrega un `LoweredFrontendModule` con campos privados. La única frontera productiva del bundle es `VerifiedBackendModule::lower_and_verify(lowered)`: valida el frontend en `verified_ir`, deriva Resource SSA, comprueba relaciones estructurales frontend→Resource SSA y Resource SSA→Resource Low-Level, deriva la vista escalar cuando aplica y verifica layouts/Drop. `verified_ir` no depende de Resource IR. `verify_resource_low_level_relation` coteja independientemente identidad, firmas, ValueId, operaciones, OwnerModel, CFG y metadata; no vuelve a ejecutar el lowering que produce el low-level. Los backends validan el bundle antes de emitir. El bundle no conserva el frontend. Las relaciones y consistencias tienen regresiones ejecutables, pero no demuestran preservación matemática frontend→ejecutable. Rust usa su ruta Cargo/rustc.

La etapa posterior de demostración formal se define en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md). La formalización probará relaciones de preservación sobre esta IR y Resource SSA canónicas; no introduce una IR formal ejecutable paralela ni cambia sus límites actuales. Véase [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) y el gate de inicio en [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md).

Las futuras operaciones paralelas/vectoriales y de acelerador deberán incorporarse a esta arquitectura común con efectos, memoria, ownership, layouts y relación de preservación explícitos; el diseño está en [COMPUTACION_PARALELA_VEGA.md](COMPUTACION_PARALELA_VEGA.md) y [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md). No se declara que estas instrucciones estén actualmente modeladas.

## Límite actual de procedencia y desacoplamiento

La procedencia frontend se usa durante lowering y validación, pero no forma parte de Resource SSA ni es fuente de decisiones semánticas del generador. `VerifiedBackendModule::lower_and_verify` recibe el resultado tipado de `ir_lowering::lower_for_backend`, deriva sus representaciones y planes Drop, vuelve a validarlas y conserva solo el bundle. No acepta Scalar SSA, Resource SSA ni Resource Low-Level como argumentos independientes. `ResourceSsaModule` verifica sus propios datos; la relación directa coteja frontend y Resource SSA antes de descartar el frontend; `verify_resource_bundle` valida Resource SSA y llama a una relación independiente de campos entre Resource SSA y Resource Low-Level. Los emisores C/ASM directos repiten ese gate. En la ruta Resource actual, los emisores recorren Resource SSA para generar sus instrucciones nativas; Resource Low-Level queda enlazada y validada, pero no es todavía la fuente única de operaciones de codegen. La relación conserva especializaciones tipadas ya seleccionadas, pero no demuestra desde el AST la corrección general de cada sustitución genérica ni todos los efectos operacionales Resource. Alterar metadata, Resource SSA o low-level se rechaza antes de emitir.

El bundle atómico mantiene juntas declaraciones tipadas, firmas, layouts, contratos externos/borrow y planes Drop verificados. Esta correlación de procedencia no prueba por sí misma que el lowering preserve la semántica frontend; esa obligación permanece pendiente del gate P0 y de la verificación formal prevista.

## 1. Objetivo y reglas

La IR es una representación semántica independiente de la CPU, del ABI y de los lenguajes de salida. No es C, no es ensamblador y no es una copia del AST.

Su contrato es preservar la semántica ya comprobada por el frontend y hacer explícitas las operaciones que los backends deben implementar: tipos, flujo de control, movimiento, préstamo, transferencia de ownership y destrucción.

Reglas obligatorias:

1. El frontend es quien decide si un programa Vega es válido. La IR no inventa contratos ni deduce reglas de ownership a partir de nombres.
2. Cada representación debe pasar su verificador tipado antes de que un backend pueda consumirla: \`verified_ir::verify_frontend\` y \`verified_ir::verify\` para frontend/scalar, \`resource_ir::verify\` para Resource SSA y \`verified_backend::verify_resource_bundle\` para la pareja Resource SSA/Resource low-level.
3. Un backend no puede cambiar ni eliminar una operación de movimiento, préstamo, liberación, comprobación o efecto para conseguir generar código.
4. Una instrucción o tipo que el verificador no admita se rechaza. No hay conversión a punteros o enteros genéricos ni fallback a otro backend.
5. Esta especificación describe el subconjunto v0 realmente modelado, no afirma que todos los tipos de Vega ya se puedan bajar a esta IR.

## 2. Modelo estructural

La estructura pública de \`ScalarLowLevelModule\` es una lista de funciones escalares. Esta representación es independiente de \`FrontendModule\`, \`ResourceSsaModule\` y \`ResourceLowLevelModule\`. Cada función escalar contiene:

- Un nombre único.
- Una lista ordenada de parámetros, cada uno asociado a un local y un modo de ownership.
- Un tipo de retorno.
- Una tabla de locales.
- Un bloque de entrada.
- Una lista de bloques básicos en orden denso.

Los identificadores son índices tipados:

- \`LocalId\`: slot de una variable o parámetro.
- \`ValueId\`: resultado SSA de una instrucción.
- \`BlockId\`: bloque básico.

No se puede intercambiar accidentalmente un ID de una categoría por otro. Los IDs de bloque deben cumplir \`blocks[n].id == BlockId(n)\`.

Cada bloque tiene una secuencia de instrucciones y exactamente un terminador. No existen instrucciones después del terminador.

### 2.1 Valores SSA y locales

Los resultados de instrucciones son valores SSA con \`ValueId\` único y tipo declarado. El verificador comprueba que el tipo declarado coincide con el tipo que produce la instrucción.

Un valor SSA debe estar definido antes de utilizarse. Si se usa desde otro bloque, su bloque de definición debe dominar el punto de uso. La v0 no tiene instrucciones phi ni parámetros de bloque: los valores que deban sobrevivir a una unión de caminos se guardan en locales. El estado de esos locales se une mediante análisis de flujo.

Los valores propietarios temporales no pueden cruzar un borde de bloque en v0. Deben transferirse a un local, consumirse por una llamada propietaria o retornarse en el mismo bloque en que se producen. Así el análisis de propiedad no depende de una phi implícita.

## 3. Sistema de tipos v0

| Tipo | Clasificación | Significado |
|---|---|---|
| \`Unit\` | Sin almacenamiento | Ausencia de valor de retorno |
| \`Bool\` | Copy | Booleano |
| \`I64\` | Copy | Entero con signo de 64 bits |
| \`F64\` | Copy | IEEE-754 binary64 |
| \`String\` | Propietario | Cadena Vega no-Copy |
| \`Resource(name)\` | Propietario | Recurso opaco identificado por tipo |
| \`Ref[Shared, T]\` | Copy | Préstamo compartido temporal |
| \`Ref[Mutable, T]\` | No-Copy | Préstamo mutable exclusivo temporal |

Las referencias son valores temporales creados por \`Borrow\`. En v0 no pueden almacenarse en locales, retornarse ni sobrevivir a \`EndBorrow\`.

\`Resource(name)\` expresa que un valor tiene un dueño y requiere destrucción. No define su layout, asignador ni destructor concreto. Esos datos tendrán que proceder de una definición de tipo y de un contrato de destrucción verificado antes de que C o ASM puedan generar código para ese recurso.

\`Unit\` no puede ser un local ni un parámetro. Un retorno prestado tampoco está permitido sin procedencia verificable.

## 4. Firmas y modos de parámetros

Cada parámetro tiene tipo y modo:

- \`Read\`: préstamo de solo lectura. Para tipos Copy se pasa el valor; para recursos se pasa \`Ref[Shared, T]\`.
- \`Mut\`: préstamo mutable exclusivo. Se pasa \`Ref[Mutable, T]\`.
- \`Own\`: transferencia de propiedad. Se pasa un valor de tipo T; si T es propietario, el argumento se consume.

La firma se obtiene de la tabla de locales de la función. Las llamadas solo pueden resolver nombres presentes en la tabla de firmas del módulo; las llamadas sin contrato se rechazan.

El verificador comprueba aridad, tipo y modo de cada argumento. También rechaza aliasing incompatible en la misma llamada: dos argumentos que presten el mismo local no pueden incluir un préstamo mutable.

Los contratos FFI se incorporarán a esta misma frontera de firmas cuando el frontend produzca la IR. La IR no crea contratos externos implícitos.

## 5. Instrucciones

Todas las instrucciones productoras declaran un \`ValueDef { id, ty }\`. El verificador calcula el tipo esperado y compara la anotación. Las instrucciones sin resultado deben declarar \`result = None\`.

| Instrucción | Efecto |
|---|---|
| \`Const(value)\` | Produce Bool, I64 o F64 a partir de un literal tipado |
| \`LoadCopy(local)\` | Lee un local inicializado cuyo tipo sea Copy |
| \`Store(local, value)\` | Escribe un valor del mismo tipo en un local mutable |
| \`Unary(op, value)\` | Operación unaria tipada |
| \`Binary(op, left, right, semantics)\` | Operación binaria tipada con política semántica explícita |
| \`Call(callee, args)\` | Llamada directa a una firma conocida |
| \`Print(value)\` | Efecto explícito de salida escalar |

\`ScalarLowLevelModule\` solo acepta el subconjunto escalar Copy. No contiene
operaciones \`MoveOut\`, \`Borrow\`, \`EndBorrow\` ni \`Drop\`, y rechaza locales
propietarios y referencias almacenadas. Esos nombres pertenecen a la
representación escalar histórica, no a las instrucciones vigentes de Scalar SSA.
Los movimientos, préstamos, llamadas propietarias y destrucciones actuales
pertenecen al CFG de ownership frontend, al \`OwnerModel\` y a las operaciones
verificadas de Resource SSA; no se reconstruyen ni se verifican en Scalar SSA.

### 5.1 Operaciones y aritmética

Las operaciones unarias v0 son negación numérica y negación lógica. La negación de I64 requiere declarar \`OverflowMode::Checked\` o \`OverflowMode::Wrapping\`; la negación F64 y la operación lógica no admiten una política de overflow.

Las operaciones binarias v0 incluyen suma, resta, multiplicación, igualdad/desigualdad y comparaciones. AND/OR conservan short-circuit y se representan mediante ramas CFG; no son instrucciones binarias escalares. Cada operación binaria requiere la semántica apropiada:

- \`Integer { overflow }\`: aritmética I64.
- \`IntegerComparison\`: comparación de enteros sin política de overflow.
- \`FloatIeee\`: operaciones y comparaciones F64 IEEE-754.
- \`Equality\`: igualdad de tipos Copy compatibles.

La IR transporta la política de overflow elegida por el frontend; no la elige el backend. La especificación del lenguaje debe determinar esa política antes de bajar operaciones aritméticas. División y módulo no forman parte de la IR v0 hasta que Vega establezca normativamente su comportamiento ante división por cero y overflow.

## 6. Terminadores y CFG

Cada bloque termina con exactamente uno de:

- \`Jump(target)\`: transferencia incondicional.
- \`Branch(condition, then, else)\`: bifurcación con condición Bool.
- \`Return(value?)\`: retorno con el tipo declarado por la función.
- \`Unreachable\`: salida no retornante explícita.

El grafo debe tener destinos existentes, un único bloque de entrada y ningún bloque inalcanzable. Los backends no pueden inferir caminos adicionales.

\`Unreachable\` no significa que sea lícito omitir destructores. Antes de ese terminador se deben destruir o transferir los recursos locales y finalizar los préstamos activos. El significado de panic/unwind debe quedar representado mediante instrucciones y contratos explícitos; nunca se presupone.

## 7. Ownership en el pipeline de producción

Las reglas semánticas de propiedad se comprueban primero por el ownership
checker y quedan explícitas en \`Ownership CFG\`. \`OwnerModel\` y Resource SSA
representan y verifican identidades, ubicaciones, movimientos, préstamos,
transferencias y Drop. El verificador de Scalar SSA no mantiene estado de
ownership: solo acepta locales y valores Copy.

El análisis de ownership mantiene estado por lugar (incluidas las proyecciones
de campos) y un conjunto de préstamos activos.

Estados de locales:

- \`Uninitialized\`: sin valor inicializado.
- \`Initialized\`: contiene un valor disponible.
- \`Moved\`: la propiedad fue transferida.
- \`Dropped\`: el destructor ya se ejecutó.
- \`Unavailable\`: no contiene un dueño en ninguno de los caminos unidos.
- \`MaybeInitialized\`: algunos caminos conservan un valor y otros no.
- \`BorrowedRead\` / \`BorrowedMut\`: parámetro prestado que no pertenece al callee.

Reglas:

1. Solo un local inicializado se puede leer, mover, prestar o destruir.
2. El evento \`Move { place }\` del Ownership CFG solo se permite para un recurso propietario. No se puede mover un parámetro \`Read\` o \`Mut\`. \`MoveOut\` es el nombre histórico de la representación escalar anterior, no una operación vigente de Scalar SSA.
3. \`Drop\` solo se permite para un propietario que todavía esté inicializado. El segundo Drop se rechaza.
4. Un local propietario no se puede sobrescribir mientras conserve el dueño anterior. Primero debe moverse o destruirse.
5. Un propietario que llega a Return o Unreachable debe haber sido movido o destruido exactamente en ese camino.
6. El verificador une el estado de cada local entre todos los predecesores. Si solo algunos caminos lo inicializan, mueven o destruyen, el resultado es conservador y no permite leer ni liberar como si el estado fuese uniforme.
7. Un préstamo compartido puede coexistir con otros préstamos compartidos del mismo local. Un préstamo mutable es exclusivo.
8. Mientras exista un préstamo, el local origen no puede moverse, sobrescribirse ni destruirse. Un préstamo mutable también impide lecturas directas.
9. Todo préstamo debe terminar mediante \`EndBorrow\` antes de salir de la función.
10. Los conjuntos de préstamos activos deben coincidir en una unión de caminos. Los préstamos que solo existan en una rama deben finalizar antes de la unión.
11. Las llamadas deben tener una firma verificable y no pueden introducir aliasing mutable incompatible.
12. Los valores propietarios temporales se consumen exactamente una vez y en su bloque de definición; se guardan en locales para cruzar bloques.

Los análisis de Ownership CFG y OwnerModel se ejecutan como análisis de flujo
hacia delante hasta alcanzar un punto fijo. No se limitan a una única pasada ni
asumen que el cuerpo de un bucle se ejecuta una sola vez.

### 7.1 Representaciones actuales e históricas de ownership

- **Representación escalar histórica:** \`MoveOut\`, \`Borrow\`, \`EndBorrow\` y \`Drop\` aparecían en una forma anterior de la IR escalar. No son variantes del \`ScalarLowLevelModule\` vigente.
- **Scalar SSA vigente:** admite el subconjunto Copy descrito en la sección 5; no modela ownership ni toma decisiones de destrucción.
- **Ownership CFG:** expresa en orden los eventos \`Move\`, \`BorrowShared\`, \`BorrowMut\`, \`EndBorrow\` y \`Drop\`, junto con las operaciones y terminadores del frontend verificado.
- **OwnerModel:** representa identidades \`OwnerId\`, ubicaciones, transiciones, préstamos, transferencias y acciones de Drop. \`UnwrapTry\` deriva el payload de un padre \`Result\` activo; una ubicación o identidad padre ausente o ambigua se rechaza.
- **Resource SSA:** conserva las operaciones Resource, efectos de ownership, metadata, layouts y el OwnerModel verificado. El grafo de expresiones `ValueId` es acíclico; el verificador rechaza referencias inexistentes y ciclos. Los emisores recorren iterativamente las dependencias de evaluación para que la profundidad del grafo no determine la profundidad de la pila.
- **Resource Low-Level:** deriva actualmente mediante copia de tipos, valores, instrucciones y CFG, con `u32` de bloque representado como `BlockId`. La relación independiente compara los campos semánticos y conserva el OwnerModel; el emisor Resource actual sigue recorriendo Resource SSA después de validar la pareja.
- **Drop:** los planes \`DropGluePlan\` se derivan de Resource SSA y metadata verificada; la emisión no reconstruye destructores desde AST ni desde una representación escalar.

## 8. Verificador de Scalar SSA

La API pública es:

\`\`\`rust
verified_ir::verify(&module) -> Result<(), Vec<Diagnostic>>
\`\`\`

El verificador de Scalar SSA es independiente de \`ast\`, \`typeck\`, \`checker\`,
\`codegen\` y \`asm_codegen\`. Vuelve a comprobar la coherencia estructural y tipada
del módulo escalar; no verifica movimientos, préstamos, destrucción ni
transferencias propietarias. Esas garantías corresponden a las representaciones
de ownership y Resource descritas arriba.

Comprueba:

- IDs, bloques densos, destinos del CFG y alcanzabilidad.
- Unicidad de nombres de función y ValueId.
- Tipos de resultados contra las reglas de cada instrucción.
- Definiciones SSA, orden de uso y dominancia.
- Firmas, aridad, tipos, modos y aliasing en llamadas.
- Que los locales y resultados admitidos pertenezcan al subconjunto escalar Copy.

La verificación informa diagnósticos estructurados con función, bloque e instrucción. Un módulo que no pase el verificador no se debe entregar a ningún backend.

El bundle solo solicita esta vista cuando sus recursos permiten usar el
subconjunto escalar. La incapacidad de representar una operación se devuelve
como `ScalarLoweringOutcome::Unsupported` y conserva la ruta Resource SSA; un
fallo del verificador Scalar SSA permanece como error y se propaga.

## 9. Lowering desde el frontend y gate de compilación

El lowering de fuente está en \`src/ir_lowering.rs\` y recibe el \`Program\` inmutable, \`TypeFacts\` de typeck y \`OwnershipFacts\` del checker. No vuelve a inferir el tipo ni el modo de una expresión por el nombre de una función.

Los hechos que se transfieren son:

- Tipo resuelto por expresión y tipo esperado de cada argumento.
- Tipo concreto por variable, head genérico y clasificación \`Copy/Owned\`.
- Clasificación de \`Copy/Owned\` de expresiones y tipos de retorno.
- Modo \`read/mut/own\` comprobado por ownership para cada expresión usada.
- Lista de cuerpos cuyo análisis de ownership terminó sin errores.
- En las llamadas se conserva el modo de cada argumento y del receptor, además de su tipo esperado. Los intrínsecos polimórficos con parámetro \`dyn read\` se representan como \`AnyRead\`, un comodín permitido exclusivamente como tipo esperado de un argumento \`read\`; no se permite para \`mut\`, \`own\`, almacenamiento ni retorno.

Las claves basadas en identidad de nodos AST son efímeras y solo sirven para enlazar hechos durante esa compilación. No forman parte de la IR pública ni se serializan.

El lowering crea un \`FrontendModule\`, una representación estructurada y tipada independiente del AST. Conserva expresiones, llamadas, declaraciones, asignaciones, retornos explícitos e implícitos, ramas, bucles, patrones, parámetros, atributos, genéricos, async y origen \`from\`.

La compilación ejecuta obligatoriamente:

\`\`\`text
Lexer / Parser
     ↓
typeck + contratos
     ↓
ownership checker
     ↓
ir_lowering::lower_for_backend(...) -> LoweredFrontendModule
     ↓
VerifiedBackendModule::lower_and_verify(lowered)
     ├─ resource_ir::lower_and_verify(&frontend) -> ResourceSsaModule
     ├─ ir_pipeline::attach_runtime_instances(...)
     ├─ resource_ir::lower_to_low_level(&resources) -> ResourceLowLevelModule
     └─ verified_backend::verify_resource_bundle + planes Drop + vista Scalar SSA
     ↓
backend seleccionado (C / ASM / Rust / cabecera FFI)
\`\`\`

Si el lowering no puede conservar un tipo o modo, devuelve un diagnóstico. Si la IR no pasa el verificador, no se permite ejecutar ningún generador.

**Límite importante de esta etapa:** el frontend materializa un CFG de ownership con una única secuencia ordenada de `OwnershipInstruction::Event` y `OwnershipInstruction::Operation`, préstamos identificados, proyecciones por campo y terminadores. El verificador reconstruye el CFG y procesa los eventos respetando el orden de las operaciones. La unión puede fusionar IDs distintos de una vista persistente solo cuando coinciden titular y modo en ambos caminos; conserva todos los orígenes e IDs alias y rechaza uniones ambiguas o incompletas. El lowering fuente todavía no llena `ScalarLowLevelModule.functions` para todo el programa. La ruta escalar de producción usa SSA low-level desacoplada del AST; los recursos usan Resource SSA enlazada y su representación low-level explícita, sin snapshot frontend retenido. C y ASM consumen el bundle verificado, con lowerings propios por subset y rechazos por operación.

La comparación del CFG almacenado en `FrontendModule` vuelve a ejecutar el
builder canónico existente y compara su resultado. Detecta discrepancias entre
el CFG persistido y esa bajada; no es una implementación de verificación
independiente, una prueba formal ni evidencia de que el builder no tenga errores
sistemáticos. Tampoco certifica el comportamiento de bibliotecas externas
arbitrarias, que siguen siendo fronteras de confianza.

## 10. Pruebas v0

Las pruebas del verificador de Scalar SSA cubren aceptación de retornos
escalares, tipos falsificados, valores no dominantes y política explícita de
overflow. Las pruebas de ownership que antes construían una IR escalar con
\`MoveOut\`, \`Borrow\`, \`EndBorrow\` y \`Drop\` se trasladaron a \`ir_lowering\`: parten
de programas Vega y verifican Ownership CFG, OwnerModel y Resource SSA. Incluyen
movimientos y uso posterior, préstamos incompatibles, liveness y finalización,
aliasing mutable, transferencias entre funciones, cleanup en retornos,
movimientos parciales/reinicialización y rechazo de modelos con Drop duplicado
o ausente.

La relación caso por caso entre los 17 tests originales y la cobertura actual,
incluidas las pruebas suplementarias y sus límites de etapa, está documentada
en [OWNERSHIP_RESOURCE_SSA_COVERAGE.md](OWNERSHIP_RESOURCE_SSA_COVERAGE.md).

Las pruebas de \`ir_lowering\` ejecutan el lexer, parser, typeck, ownership checker, lowering y verificador reales sobre programas Vega que contienen llamadas, retorno escalar implícito, \`own String\`, intrínsecos \`read\` polimórficos y retornos implícitos a través de ramas \`if/else\`.

Estas pruebas comprueban el gate frontend y el verificador estructurado; no sustituyen las pruebas semánticas del frontend ni la certificación de cada backend. Los fixtures de seguridad prueban además la generación y ejecución directa de String desde Resource SSA en C y ASM para el subconjunto documentado.

## 11. Límites explícitos y siguientes extensiones

La IR low-level SSA de `ScalarLowLevelModule.functions` todavía no recibe el lowering completo de programas fuente. El frontend CFG y el OwnerModel sí representan proyecciones de campos/payloads, movimientos parciales y préstamos identificados; esas capacidades no deben confundirse con su materialización en la IR low-level escalar. Permanecen pendientes en esa IR y en su integración:

- Lowering de proyecciones de campos/payloads y movimiento parcial de structs/enums desde el frontend al CFG/SSA low-level.
- Perfiles físicos completos para targets distintos de x86-64 Linux/System V y AArch64 Linux LP64; los perfiles de layout no implican soporte de codegen ni del runtime para ese target.
- Glue de producción y ejecución de runtime para todos los contenedores/FFI. String tiene soporte acotado y probado en C/ASM; Map tiene soporte recursivo por especializaciones concretas en C/ASM; List tiene operaciones Resource ejecutables en subsets concretos de C/ASM (incluida la ruta limitada `List[Int]` en ASM). Struct/Option/Result también tienen lowering acotado cuando layout, payload y Drop están verificados. Ninguno de estos subconjuntos equivale a soporte genérico universal.
- Integración completa de la monomorfización de funciones con la especialización y verificación de layouts/planes de Drop genéricos.
- Operaciones de reemplazo a través de parámetros \`mut\` propietarios.
- Lowering completo de las regiones/liveness de préstamos del CFG frontend a la IR low-level SSA, incluido el fin en último uso y la conservación interprocedimental.
- Pruebas exhaustivas de destrucción exactamente una vez en todos los caminos del CFG.
- Efectos, async/futures como máquina de estados, concurrencia y contratos FFI como instrucciones ABI completas.
- División y módulo con semántica definida por Vega.

La representación frontend conserva actualmente metadata de genéricos, async, atributos y \`from\`, pero eso no equivale a que la semántica de monomorfización, suspensión async o procedencia de vistas ya se encuentre materializada en el CFG de bajo nivel.

Los layouts fuente se conservan ahora en \`FrontendModule.layouts\`. El verificador comprueba la forma del layout y materializa los tipos no genéricos del perfil x86-64 Linux/System V; los genéricos siguen como plantillas, y los opacos Rust nativos no se convierten en layouts C supuestos. \`DropGluePlan\` produce el grafo recursivo de destrucción y \`execute_drop_glue\` permite instrumentar sus llamadas. Una prueba adicional compila y ejecuta un probe C generado desde ese plan para contar destructores reales. Este probe no sustituye todavía al backend C de producción ni habilita tipos propietarios en C/ASM.

El harness `multi_function_drop::execute_verified_drop_program_path` coordina llamadas Vega directas entre frames: instala argumentos `own` en el callee, devuelve automáticamente los resultados propietarios a temporales del caller y conserva `DropOwnerId` a través de llamadas encadenadas. Las rutas CFG siguen siendo seleccionadas por los tests; no se evalúan condiciones ni se ejecuta aún un programa Vega arbitrario. Las llamadas indirectas/externas sin cuerpo y los préstamos de recursos entre frames se rechazan, y panic/unwind, async y genéricos sin especializar siguen fuera de este harness.

El builtin de red `Request` se registra como un struct con cuatro campos `String` propietarios y plan recursivo de Drop; `Listener` y `Conn` mantienen su descriptor de handle runtime.

`Future[T]` conserva una obligación `DeferredAsyncFuture` no ejecutable hasta que exista el lowering de la state machine async. No recibe tamaño ni destructor supuesto; el ejecutor y el probe C lo rechazan. El gate solo acepta ese diferimiento dentro de funciones async, que los backends actuales siguen rechazando.

Los layouts y el glue de producción deben conectarse a la IR común, especializarse con genéricos concretos y probar destrucción exactamente una vez en todos los caminos antes de ampliar los backends. Esos elementos no se pueden fingir con \`Resource(name)\` ni con un puntero genérico.

Estado de integración:

- `src/verified_ir.rs` contiene el modelo de instrucciones CFG/SSA, el modelo frontend tipado y sus verificadores; no importa ni verifica Resource IR.
- `src/ir_lowering.rs` traduce el AST y los hechos ya calculados de typeck/ownership únicamente a `FrontendModule`, y construye el CFG de ownership por función. Resource SSA, instancias runtime y Resource low-level se derivan en etapas explícitas posteriores.
- `src/main.rs` exige lowering y verificación antes de cualquier generación C, ASM, Rust o cabecera FFI.
- ASM consume SSA escalar low-level desacoplada para el subset Copy; su ruta Resource recibe `ResourceSsaModule` y `ResourceLowLevelModule`, cuyas instrucciones usan `ResourceInstructionKind`, para String, Map/List y especializaciones con Struct/Option/Result cuando el clasificador, layout y Drop lo admiten. C consume esas representaciones en sus propios subconjuntos. Resource SSA/low-level no conservan snapshots frontend; `resource_ir` valida Resource SSA y `verified_backend::verify_resource_bundle` valida su correspondencia con low-level antes de exponer el bundle. Los emisores directos también conservan el gate de correspondencia y no reconstruyen semántica desde el frontend ni desde el otro backend. Cada backend sigue rechazando operaciones que no implemente. La correspondencia formal entre el frontend y Resource SSA sigue pendiente.
- C no recibe el AST durante la emisión de producción: su emisor de recursos lee firmas, tipos, contratos y layouts del `ResourceSsaModule` enlazado. El subconjunto actual incluye `String`, `Result` en especializaciones concretas, `List` con elementos admitidos y especializaciones recursivas de Map con claves `Int`/`String` y valores `Int`, `Bool`, `String` o `List`/`Map` admitidos recursivamente, con operaciones y límites documentados en `docs/BACKENDS_C_ASM.md`. Rechaza FFI, claves sin Hash/Eq verificados, otras especializaciones y operaciones sin lowering C completo.
- El lowering fuente materializa SSA escalar y Resource low-level para los subconjuntos que ya tienen representación y verificación, mediante llamadas tipadas independientes. No convierte todavía toda la semántica del frontend (proyecciones, movimientos parciales, liveness de préstamos y especializaciones genéricas completas) a un bundle autocontenido; el soporte es parcial y por backend/target.

Orden de trabajo posterior:

1. Endurecer casos límite de ramas anidadas, patrones, bucles, retornos y joins de préstamos; ampliar las regresiones positivas y negativas.
2. Extender las regresiones de orden de eventos/operaciones y las uniones de préstamos persistentes en ramas anidadas, bucles y terminaciones.
3. Conectar el CFG frontend con la IR low-level SSA o consolidar ambos modelos sin perder proyecciones ni estados por campo.
4. Integrar los layouts verificados y el Drop glue recursivo en la IR común, completar la especialización genérica y las pruebas de destrucción por camino.
5. Completar y certificar las rutas Resource ASM existentes (String, Map/List y tipos nominales/Option/Result admitidos) mediante fixtures por instrucción, especialización y target; extender `for`, `match`, proyecciones o Drop solo cuando el modelo low-level preserve sus contratos.
6. Migrar C a la misma IR, conservando su cobertura actual de tipos, colecciones, FFI y destrucción.
7. Ampliar y hacer exhaustiva la cobertura diferencial por operación/especialización más allá del corpus actual. Los resultados 23/23 positivos y 11/11 negativos del auditor son relativos a los fixtures de ese commit, no prueban todas las combinaciones.

1. Exportar movimientos, préstamos, fin de préstamos/último uso, inicialización y liberaciones como eventos de ownership en IR.
2. Bajar el frontend estructurado a CFG/SSA preservando esos eventos y limpiar recursos en todos los caminos.
3. Añadir proyecciones de campo, ownership por proyección y uniones compatibles con movimiento parcial.
4. Definir layouts, destructores recursivos y procedencia/lifetimes \`from\`.
5. Hacer que ASM consuma la IR verificada de forma incremental.
6. Migrar C a la misma IR tras cubrir las capacidades que ya soporta el backend C.
7. Añadir pruebas diferenciales de ambos generadores desde la misma IR.

