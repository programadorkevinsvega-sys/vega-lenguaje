# Backends de generación C y ensamblador de Vega

La arquitectura normativa del compilador está definida en [ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md). Este documento concreta el comportamiento, límites y estado de los backends C y ASM.

Las futuras operaciones paralelas y targets de acelerador deben preservar estos límites de backend y compartir los contratos semánticos; véase [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md) y [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md). La documentación no habilita lowering nuevo en C/ASM ni cambia el alcance de P0.

La decisión aprobada para demostrar posteriormente la preservación de estos backends está en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md), con semántica en [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) y gates en [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). Las pruebas diferenciales actuales siguen siendo evidencia empírica; no equivalen a demostraciones formales ni amplían los subconjuntos descritos aquí.

## Límite actual de procedencia de frontend

La frontera productiva de C y ASM recibe un `VerifiedBackendModule` inmutable. La ruta productiva usa `ir_lowering::lower_for_backend`, que coteja cada función con la fuente y los hechos de typeck/ownership y entrega un `LoweredFrontendModule` con campos privados. El bundle productivo exige ese wrapper; el constructor que acepta un `FrontendModule` crudo solo existe en tests. El pipeline ejecuta `resource_ir::lower_and_verify`, que valida Resource SSA y coteja directamente sus funciones, valores, CFG, LoanId, holder y fin condicional de préstamos, obligaciones de OwnerModel, layouts y especializaciones contra el frontend; `ir_pipeline::attach_runtime_instances` vuelve a ejecutar esa relación después de adjuntar instancias runtime. Luego deriva Resource Low-Level y `verify_resource_bundle` ejecuta una relación independiente de campos, sin invocar de nuevo el lowering. Resource SSA y Resource Low-Level son autocontenidas y no retienen snapshot frontend. Los emisores Resource validan la pareja antes de generar código, pero actualmente recorren Resource SSA como fuente de operaciones nativas; low-level es una vista enlazada/verificada, no todavía la única fuente de instrucciones del codegen. Estas relaciones son validaciones ejecutables con regresiones negativas, no pruebas matemáticas.

ASM posee dispatch scalar y Resource con subsets concretos. El inventario de capacidades debe estar conectado a la validación antes de emitir, y cada caso `Supported` necesita fixture que compile y ejecute en su tipo/target. Los resultados 23/23 de una auditoría describen solo el corpus de fixtures de ese commit, no una prueba universal de todas las combinaciones de instrucciones/tipos.

## Decisión de diseño

Vega tendrá dos backends de generación nativa seleccionables:

- **C**: genera código C y utiliza GCC o Clang para compilar y enlazar el binario.
- **ASM**: genera instrucciones nativas para un target/ABI concreto y utiliza el ensamblador y enlazador correspondientes.

Ambos forman parte de la arquitectura final **frontend común → IR intermedia verificada de Vega → backends independientes**. El bundle de entrada verificada ya comparte SSA escalar y operaciones Resource low-level explícitas; la cobertura de lowering sigue siendo parcial y específica por backend. El estado concreto se detalla más abajo.

La selección del backend no cambia el lenguaje, el sistema de tipos ni las reglas de ownership. Lexer, parser, resolución de nombres, type checker y verificador de ownership se ejecutan antes de cualquier generación. Ningún backend puede omitir esos análisis ni relajar sus diagnósticos.

Esta etapa **no implementa self-hosting**. El compilador sigue escrito en Rust.

## Comandos

C es el backend predeterminado para programas Vega ordinarios, por compatibilidad:

```sh
vega --build -o programa programa.lang
vega --build --backend=c -o programa programa.lang
vega --emit-c programa.lang
```

Ensamblador se selecciona explícitamente:

```sh
vega --emit-asm programa.lang
vega --build --backend=asm -o programa programa.lang
```

También se acepta la forma `--backend asm`. `--emit-asm` imprime el fuente ensamblador; `--build --backend=asm` escribe un archivo `.s` y ejecuta el driver GCC/Clang para ensamblar y enlazar el ejecutable.

La implementación inicial de ASM está limitada a **x86-64 Linux, ABI System V, sintaxis GNU AT&T**. El driver de compilación debe informar un target x86_64 Linux. No se afirma soporte para Windows, macOS, AArch64 u otras arquitecturas.

El uso explícito de `--backend=c` o `--backend=asm` evita la selección automática del backend Rust. Los programas que declaran `extern "Rust"` deben seguir por la ruta Rust nativa existente sin `--backend=c|asm`; no se convierten a C ni se mezclan ABI. El backend ASM rechaza todos los bloques FFI en esta etapa. C y ASM tampoco se mezclan dentro de un mismo programa.

## Estado actual del código

Es importante separar la arquitectura aprobada del código que existe hoy:

- El frontend común ejecuta typeck/contratos y ownership antes de cualquiera de los generadores.
- `src/ir_lowering.rs` conserva tipos, modos de acceso, declaraciones del módulo y expresiones tipadas en `FrontendModule`.
- La verificación del frontend, Resource SSA y Resource low-level es un gate obligatorio antes de cualquier generación C, ASM, Rust o cabecera FFI. Para el CFG frontend reconstruye el grafo, contrasta eventos/operaciones/terminadores y verifica los estados de ownership por caminos.
- El CLI construye `VerifiedBackendModule` después de `ir_lowering::lower_for_backend`; esa ruta coteja las funciones con AST y hechos de typeck/ownership, y el bundle repite los gates de frontend/Resource antes de derivar low-level y Drop. El bundle no conserva un snapshot frontend antes de exponerlo a C/ASM. La verificación Resource no usa el frontend. Siguen pendientes la prueba formal de preservación frontend→IR y la relación source-to-specialization; la selección de la vista escalar todavía ocurre mientras el frontend está disponible.
- C y ASM emiten SSA low-level compartida para el subset escalar Copy. Para recursos, la frontera productiva parte del `VerifiedBackendModule`; las entradas directas de emisión verifican la pareja `ResourceSsaModule`/`ResourceLowLevelModule` antes de aceptar o emitir. Low-level conserva `ResourceInstructionKind`, valores y CFG y la relación coteja también OwnerModel y metadata. Los emisores Resource actuales usan Resource SSA para recorrer operaciones; no reconstruyen semántica desde frontend ni desde el otro backend. La relación preserva el contrato de low-level, pero no declara que low-level sea ya la única fuente de operaciones del codegen. El generador AST histórico está limitado a pruebas de regresión. La generación de cabeceras FFI sigue siendo una operación separada.
- El runtime C usado por el generador se conserva como fragmentos ordenados bajo `src/runtime_c/`. El backend los concatena al emitir para que el C generado sea autocontenido; `src/runtime.h` permanece como umbrella para consumidores C directos. La separación no cambia la implementación ni los contratos del runtime.
- `resource_c_codegen` solo admite el subconjunto que implementa de forma completa. C soporta `String`, `Result` con payloads que tengan representación y Drop C verificados, `List[Int]`, `List[String]` y listas de structs no genéricos con layout concreto verificado. La iteración de structs expone un préstamo de lectura al elemento mientras se ejecuta el cuerpo del bucle; la colección no puede modificarse durante ese préstamo. El Drop de la lista retira cada ID dinámico y destruye recursivamente cada elemento. También admite especializaciones recursivas de `Map` con claves `Int` o `String` y valores `Int`, `Bool`, `String` o `List`/`Map` de tipos admitidos recursivamente. Para Map se implementan inserción/actualización, búsqueda, `contains_key`, `keys`, `values` cuando existe una representación de lista compatible, `len`, `is_empty`, eliminación y `clear`; claves y valores conservan identidades dinámicas independientes, y el Drop recursivo libera las entradas. Las claves String, los valores propietarios y las listas resultado usan lowering explícito. Las pruebas de ejecución cubren, entre otras, `Map[String, Int]`, `Map[String, String]`, `Map[Int, List[Int]]` y `Map[Int, Map[Int, String]]`; no certifican todas las combinaciones posibles. Claves sin Hash/Eq verificados y otras especializaciones se rechazan antes de emitir código; no existe fallback al generador AST. Tampoco implica paridad con todo el soporte histórico C ni certificación global de destrucción para construcciones no probadas.
- C y ASM representan `MapClone` en Resource SSA y lo bajan para las especializaciones con clonación profunda implementada. ASM admite claves `Int`/`String` y valores `Int`, `Bool`, `String` o `List`/`Map` recursivos con hojas clonables; las especializaciones con structs se rechazan. El tipo aún no impone cotas genéricas explícitas de clonación.
- La verificación común reúne SSA escalar, Resource SSA, hechos tipados de emisión, layouts, contratos y Drop en `VerifiedBackendModule`. El input escalar se deriva desde `FrontendModule`; Resource SSA/low-level y Drop se validan/derivan desde sus representaciones autocontenidas. Cada operación Resource representada en `ResourceInstructionKind` conserva CFG, IDs y payloads y se contrasta con Resource SSA. Esto no demuestra preservación formal frontend→IR ni que todas las variantes tengan lowering nativo en C y ASM. El inventario ASM clasifica cada instrucción/valor/terminador/tipo; las variantes declaradas `Supported` deben tener lowering real y evidencia de ejecución por especialización/target.
- El vínculo de evidencia por variante Resource ASM está en [`tests/seguridad/asm-supported-execution-v1.json`](../tests/seguridad/asm-supported-execution-v1.json). El test de `asm_string_codegen` baja el fixture indicado, comprueba que aparece la variante y que el tipo de la especialización queda clasificado Supported. `audit_accepted_backends.py` exige además que cada fixture del inventario se compile y ejecute en C y ASM con el oráculo esperado.

El backend ASM sigue independiente de C y no realiza fallback. Las ampliaciones de cualquiera de los backends deben implementar operaciones y layouts directamente desde IR verificada, preservando los soportes existentes y rechazando las capacidades aún no implementadas, sin convertir el CFG a AST.

## Ruta escalar Copy del backend ASM

Esta sección describe exclusivamente la ruta escalar inicial, no el alcance completo de ASM. El generador escalar consume SSA low-level verificada para el subset Copy. Las rutas de String y Resource se describen en sus propias secciones y tienen dispatch/representaciones diferentes. La etapa escalar admite:

- valores `Int`, `Bool` y `Unit`;
- parámetros escalares de solo lectura, hasta seis argumentos, y llamadas directas entre funciones Vega;
- operaciones CFG `Declare`, `AssignLocal` y `Evaluate` sobre locales escalares; las asignaciones proyectadas se rechazan;
- suma, resta, multiplicación, comparaciones, operadores booleanos con cortocircuito y operadores unarios negación/no;
- terminadores CFG `Branch`, `Jump` y `Return`, que cubren `if/elif/else`, `while`, `break`, `continue` y retornos;
- `print(Int)` y `print(Bool)`.

El runtime mínimo de esta etapa usa `printf` de la libc para imprimir escalares. El backend emite instrucciones x86-64 directamente; no traduce a C ni usa el backend C como paso intermedio.

Desde esta ruta escalar se rechazan explícitamente Float, String/str, tipos propietarios, structs, enums, traits, impl, colecciones, imports, FFI, genéricos, async/await, closures, lambdas, terminadores `ForNext`, `Match`, `Try` y `Propagate`, Result/Option, vistas prestadas, parámetros `mut`/`own`, argumentos mutables, división y módulo. También se rechazan funciones sin retorno explícito en todos los caminos cuando su retorno no es Unit. El rechazo es preferible a una traducción incompleta.

## Subconjunto String nativo del backend ASM

Cuando el programa contiene `String`, ASM selecciona un emisor separado que recibe `ResourceLowLevelModule`, con operaciones y CFG verificados y metadata tipada ligada. El emisor admite literales UTF-8 (incluida la cadena vacía), concatenación, impresión, asignación y reemplazo de locales, movimientos, ramas, bucles, parámetros `own` y `read`, y retornos propietarios entre funciones.

Cada String propietario usa un registro nativo de siete palabras: puntero, longitud, indicador heap y los campos de identidad `OwnerId` (función, índice y clase), además del estado activo. Los movimientos copian el registro completo y limpian el origen. Los parámetros `own` transfieren el registro; los parámetros `read` usan puntero y longitud sin tomar posesión. Los retornos `String` usan un puntero oculto de resultado. Estas convenciones son ABI internas de esta implementación, no una ABI pública estable.

La concatenación reserva directamente con `malloc`; `DropOwner` libera con `free` solo un registro activo en heap y luego lo invalida. Si falla la reserva, ASM informa el error y termina con código 101. El ABI admite como máximo seis argumentos en registros enteros, contando el resultado oculto cuando corresponda; `main` debe recibir cero parámetros y retornar `Unit` o `Int`.

Esta ruta específica de String no declara paridad general con C y rechaza las operaciones que no están implementadas en este emisor. El rechazo de un tipo aquí no significa que todo ASM lo rechace globalmente: List/Map y tipos nominales con layout/Drop demostrados usan las rutas Resource descritas en las secciones siguientes. No se convierte la entrada a C ni se reconstruye ownership desde AST; cada backend conserva su propio subconjunto.

## Map nativo del backend ASM

ASM consume operaciones Resource low-level verificadas para especializaciones recursivas de `Map` con claves `Int` o `String` y valores `Int`, `Bool`, `String` o `List`/`Map` de tipos admitidos recursivamente. El runtime nativo implementa asignación dinámica, hashing con semilla, resolución de colisiones por direccionamiento abierto, crecimiento/rehash, inserción y actualización, búsqueda, indexación con claves verificadas y payloads `Int`/`Bool`/`String`, `contains_key`, `keys`, `values`, `len`, `is_empty`, eliminación, `clear`, clonación, transferencias `own`, retornos entre funciones y destrucción. La indexación de payload String es una vista de lectura; `get` y `clone` producen valores propietarios. Las proyecciones crean listas propietarias del tipo de clave o valor y conservan el orden de inserción; actualizar conserva la posición y eliminar/reinsertar coloca la clave al final. Las listas auxiliares proyectadas pueden obtenerse y destruirse; solo se indexa `List[Int]`, y la iteración read se limita a `Int`, `String` y structs verificados. Los IDs dinámicos independientes de claves, valores y elementos proyectados se retiran al reemplazar, eliminar, limpiar o destruir. Las pruebas diferenciales incluyen `Map[Int, Int]`, `Map[Int, String]`, `Map[Int, Bool]`, `Map[String, List[Int]]` y `Map[Int, Map[Int, String]]`, además de MapClone, transferencias al eliminar y destrucción de valores anidados; no certifican todas las combinaciones posibles.

Ambos backends rechazan claves sin Hash/Eq verificados y cualquier especialización que no tenga lowering y representación de Drop verificados. No hay fallback a AST ni entre backends. ASan/UBSan se usan al ejecutar las pruebas diferenciales, pero no instrumentan las instrucciones de memoria escritas a mano en ASM; esto no certifica por sí solo la seguridad de memoria del runtime.

## Seguridad y memoria

El frontend común comprueba tipos, contratos y ownership antes de llamar al backend. La ruta escalar Copy admite solo escalares y rechaza movimientos/préstamos. La ruta String conserva `OwnerId` al ejecutar `MoveOwner`, `AssignOwner` y `DropOwner`. Además hay rutas Resource especializadas para Map/List, Option/Result y structs nominales cuando sus layouts, payloads y planes Drop concretos están soportados. No debe inferirse soporte general de structs, enums, colecciones o proyecciones a partir de una especialización aislada.

El backend rechaza cualquier tipo o instrucción sin lowering verificado para la especialización/target solicitados. No se convierten tipos desconocidos a enteros/punteros, no se inventan layouts y no se generan stubs para APIs no soportadas. Nunca hay fallback automático de ASM a C. String, Map, List, Option/Result y Struct tienen rutas propias con alcances distintos: solo se admiten combinaciones que tengan representación, layout, Drop y fixture de ejecución concretos. La ruta de String raíz por sí sola no autoriza layouts ni proyecciones de otros tipos.

La evidencia de seguridad incluye fixtures diferenciales por backend, contabilidad de asignaciones/liberaciones y rutas de fallo cuando están implementadas. ASan/UBSan ayudan en C y en los runtimes enlazados, pero no instrumentan las instrucciones de memoria escritas a mano en ASM. Estas pruebas no constituyen una certificación global ni amplían el soporte más allá de las especializaciones que ejecutan efectivamente.

## Equivalencia entre backends y CI

CI ejecuta una auditoría de fixtures positivos y negativos en ambos backends, pruebas ABI y regresiones de seguridad. En el run 52462017541 del commit entonces revisado, el auditor registró 23/23 positivos aceptados por C y ASM y 11/11 negativos rechazados por ambos; los contadores observados fueron 6097/6097 alloc/free en C y 8030/8030 en ASM, con cero recursos vivos e inválidos. Estos números describen exclusivamente ese corpus y ese commit, no son una prueba exhaustiva de todas las combinaciones posibles ni sustituyen la CI del HEAD actual.

La cobertura diferencial de String, Map, List, Struct/Result y el resto de fixtures demuestra equivalencia solo para las construcciones ejecutadas; compartir `ResourceLowLevelModule` no declara paridad de todas las operaciones o tipos. La equivalencia de comportamiento no sustituye las pruebas del verificador, ownership, destrucción, préstamos y diagnósticos negativos. Cada especialización nueva exige fixtures positivos/negativos C/ASM en el target declarado.

## Límites que permanecen separados

- La interoperabilidad Rust nativa sigue siendo una ruta Cargo/rustc independiente. ABI Rust no se reemplaza ni se emula con C o ASM.
- Los programas mixtos C/Rust continúan rechazados.
- Funciones Rust genéricas y async continúan rechazadas.
- Los panics Rust mantienen el comportamiento nativo y no se traducen automáticamente a errores Vega.
- C++ no se implementa en esta etapa.
- El self-hosting de Vega queda fuera del alcance actual.

## Criterio de avance

Un tipo u operación solo se incorpora a un backend cuando existe una representación de IR completa para su semántica, una traducción correcta para el target/ABI elegido y pruebas de ejecución y rechazo.

Para operaciones que involucren recursos, el lowering debe preservar ownership, préstamos y lifetimes, así como la liberación exactamente una vez en todos los caminos relevantes. La ausencia de representación segura debe producir un error de compilación, nunca un fallback ni una degradación del tipo.
