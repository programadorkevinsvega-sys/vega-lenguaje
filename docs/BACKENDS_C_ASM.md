# Backends de generación C y ensamblador de Vega

La arquitectura normativa del compilador está definida en [ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md). Este documento concreta el comportamiento, límites y estado de los backends C y ASM.

Las futuras operaciones paralelas y targets de acelerador deben preservar estos límites de backend y compartir los contratos semánticos; véase [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md) y [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md). La documentación no habilita lowering nuevo en C/ASM ni cambia el alcance de P0.

La decisión aprobada para demostrar posteriormente la preservación de estos backends está en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md), con semántica en [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) y gates en [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). Las pruebas diferenciales actuales siguen siendo evidencia empírica; no equivalen a demostraciones formales ni amplían los subconjuntos descritos aquí.

## Límite actual de procedencia de frontend

La ruta de emisión C consume Resource SSA/low-level, metadata y Drop plans; sin embargo, el bundle de backend todavía deriva Resource SSA y planes Drop desde el frontend, y el verificador Resource contrasta `ResourceSsaModule.source`. Por tanto, la función de emisión sin AST no prueba que la construcción completa del bundle sea independiente del frontend. Ese desacoplamiento integral sigue pendiente hasta que layout/Drop/contratos estén autocontenidos y existan pruebas de independencia del bundle completo.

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
- `src/ir_lowering.rs` conserva tipos, modos de acceso, declaraciones del módulo y expresiones tipadas en `verified_ir::Module.frontend`.
- `verified_ir::verify` es un gate obligatorio antes de cualquier generación C, ASM, Rust o cabecera FFI. Para el CFG frontend reconstruye el grafo, contrasta eventos/operaciones/terminadores y verifica los estados de ownership por caminos.
- El CLI construye `VerifiedBackendModule` después del gate de `verified_ir::verify`. `verified_ir::Module.resource_ssa` enlaza la Resource SSA canónica con la SSA low-level y el frontend tipado de la misma compilación; `verify` revisa sus invariantes y `verify_with_resources` rechaza una instancia desconectada. `VerifiedBackendModule` añade los planes Drop/layout de ese módulo. C y ASM reciben esta entrada inmutable desde `generate_from_verified_backend`; no aceptan combinaciones independientes de frontend, recursos y planes Drop en la ruta de producción. El vínculo se verifica al construir el objeto; los entry points de producción verifican las invariantes internas sin volver a bajar el frontend para recrear identidades. Las API de prueba que reciben módulos sueltos conservan la comprobación de correspondencia.
- C y ASM emiten SSA low-level compartida para el subset escalar Copy. Para recursos reciben `ResourceLowLevelModule` con variantes explícitas en `InstructionKind` y hechos tipados enlazados dentro de `ResourceSsaModule`. El generador AST histórico está limitado a pruebas de regresión. La generación de cabeceras FFI sigue siendo una operación separada.
- `resource_c_codegen` solo admite el subconjunto que implementa de forma completa. C soporta `String`, `Result` con payloads que tengan representación y Drop C verificados, `List[Int]`, `List[String]` y listas de structs no genéricos con layout concreto verificado. La iteración de structs expone un préstamo de lectura al elemento mientras se ejecuta el cuerpo del bucle; la colección no puede modificarse durante ese préstamo. El Drop de la lista retira cada ID dinámico y destruye recursivamente cada elemento. También admite especializaciones recursivas de `Map` con claves `Int` o `String` y valores `Int`, `Bool`, `String` o `List`/`Map` de tipos admitidos recursivamente. Para Map se implementan inserción/actualización, búsqueda, `contains_key`, `keys`, `values` cuando existe una representación de lista compatible, `len`, `is_empty`, eliminación y `clear`; claves y valores conservan identidades dinámicas independientes, y el Drop recursivo libera las entradas. Las claves String, los valores propietarios y las listas resultado usan lowering explícito. Las pruebas de ejecución cubren, entre otras, `Map[String, Int]`, `Map[String, String]`, `Map[Int, List[Int]]` y `Map[Int, Map[Int, String]]`; no certifican todas las combinaciones posibles. Claves sin Hash/Eq verificados y otras especializaciones se rechazan antes de emitir código; no existe fallback al generador AST. Tampoco implica paridad con todo el soporte histórico C ni certificación global de destrucción para construcciones no probadas.
- C también representa y emite `MapClone` para especializaciones admitidas. ASM no implementa esa operación y la rechaza. La operación compartida en IR no amplía el subset nativo de ASM.
- La verificación común reúne SSA escalar, Resource SSA, hechos tipados de emisión, layouts, contratos y Drop en `VerifiedBackendModule`. El emisor escalar usa una SSA desacoplada de `Module.frontend`; la ruta de recursos toma los hechos tipados desde `ResourceSsaModule.source`, enlazados por igualdad exacta con el frontend validado durante la construcción del bundle. Cada operación Resource tiene ahora una variante propia en `InstructionKind` (Allocate, MoveOwner, DropOwner, MapRead, etc.); ya no se almacena como un envoltorio `Resource(...)`. La transformación conserva CFG, IDs y payloads y el verificador compara el low-level completo con la Resource SSA enlazada. C y ASM consumen las operaciones low-level y los hechos tipados del bundle común. Esto completa la migración de representación de operaciones, pero no afirma que cada backend implemente toda variante ni que los recursos se hayan descompuesto a instrucciones máquina/ABI; se mantienen rechazos y límites por subset.

El backend ASM sigue independiente de C y no realiza fallback. Las ampliaciones de cualquiera de los backends deben implementar operaciones y layouts directamente desde IR verificada, preservando los soportes existentes y rechazando las capacidades aún no implementadas, sin convertir el CFG a AST.

## Subconjunto inicial del backend ASM

El generador ASM consume SSA low-level verificada para el subset escalar, sin recorrer `Module.frontend` durante codegen. La etapa actual admite:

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

No se declara paridad general con C. Este emisor rechaza explícitamente los tipos y operaciones que no implementa, incluidos Float, colecciones, structs/enums, FFI, métodos, async y parámetros `mut`; no convierte la entrada a C ni reconstruye ownership desde AST. El backend C conserva su propio subconjunto documentado arriba.

## Map nativo del backend ASM

ASM consume operaciones Resource low-level verificadas para especializaciones recursivas de `Map` con claves `Int` o `String` y valores `Int`, `Bool`, `String` o `List`/`Map` de tipos admitidos recursivamente. El runtime nativo implementa asignación dinámica, hashing con semilla, resolución de colisiones por direccionamiento abierto, crecimiento/rehash, inserción y actualización, búsqueda, `contains_key`, `keys`, `values`, `len`, `is_empty`, eliminación, `clear`, transferencias `own`, retornos entre funciones y destrucción. Las proyecciones crean listas propietarias del tipo de clave o valor y conservan el orden de inserción; actualizar conserva la posición y eliminar/reinsertar coloca la clave al final. El soporte de List se limita a las operaciones auxiliares requeridas por Map, sus proyecciones y Drop: esta ruta solo permite indexar `List[Int]`; otras listas proyectadas pueden obtenerse y destruirse, pero no indexarse todavía. Los IDs dinámicos independientes de claves, valores y elementos proyectados se retiran al reemplazar, eliminar, limpiar o destruir. Las pruebas diferenciales incluyen `Map[Int, Int]`, `Map[Int, String]`, `Map[Int, Bool]`, `Map[String, List[Int]]` y `Map[Int, Map[Int, String]]`, además de verificar transferencias al eliminar y destruir valores anidados; no certifican todas las combinaciones posibles.

Ambos backends rechazan claves sin Hash/Eq verificados y cualquier especialización que no tenga lowering y representación de Drop verificados. No hay fallback a AST ni entre backends. ASan/UBSan se usan al ejecutar las pruebas diferenciales, pero no instrumentan las instrucciones de memoria escritas a mano en ASM; esto no certifica por sí solo la seguridad de memoria del runtime.

## Seguridad y memoria

El frontend común comprueba tipos, contratos y ownership antes de llamar al backend, y los verificadores contrastan los estados de ownership, las operaciones Resource y sus identidades. La ruta ASM escalar admite solo escalares Copy y rechaza movimientos y préstamos. La ruta String ejecuta las variantes low-level `MoveOwner`, `AssignOwner` y `DropOwner` para slots String raíz y conserva `OwnerId` en las transferencias; no habilita recursos compuestos ni proyecciones.

El backend rechaza cualquier tipo o instrucción que requiera préstamos, aliasing, movimientos, destrucción o administración dinámica que todavía no tenga lowering verificado. No se convierten tipos desconocidos a enteros/punteros, no se inventan layouts y no se generan stubs para APIs no soportadas. Nunca hay fallback automático de ASM a C. La ruta ASM de String se limita a valores String raíz: no habilita recursos compuestos ni proyecciones. Map tiene su ruta específica y su subconjunto limitado documentados arriba; el registro String nativo no habilita layouts de otros tipos.

La certificación de String incluye ejecución diferencial, contabilidad de asignaciones/liberaciones, inyección de fallo de `malloc` en ambos backends y ASan/UBSan para el C generado. ASM también se enlaza con los runtimes de sanitización y se contabilizan sus llamadas a `malloc`/`free`; las instrucciones de memoria escritas a mano en ASM no quedan instrumentadas por ASan/UBSan. Estas pruebas no constituyen una certificación global de seguridad ni amplían el soporte de colecciones, structs/enums o FFI más allá de los subconjuntos descritos en sus secciones.

## Equivalencia entre backends y CI

CI compila y ejecuta el fixture String mediante C y ASM y compara salida y código de salida. También verifica cinco asignaciones y cinco liberaciones, ausencia de memoria viva, la ruta de fallo de asignación y ASan/UBSan para C generado; para ASM verifica las llamadas reales a `malloc`/`free` y enlaza el fixture con los runtimes de sanitización. El código ASM generado no recibe instrumentación de accesos de memoria de esos sanitizadores.

La cobertura diferencial de String y Map demuestra equivalencia solo para los fixtures ejecutados; compartir `ResourceLowLevelModule` no declara paridad para todas las operaciones o tipos. La equivalencia de comportamiento no sustituye las pruebas del verificador, ownership, destrucción, préstamos y diagnósticos negativos. ASM debe seguir rechazando los tipos y operaciones fuera del subconjunto documentado.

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
