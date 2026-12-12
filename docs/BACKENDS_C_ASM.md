# Backends de generación C y ensamblador de Vega

La arquitectura normativa del compilador está definida en [ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md). Este documento concreta el comportamiento, límites y estado de los backends C y ASM.

## Decisión de diseño

Vega tendrá dos backends de generación nativa seleccionables:

- **C**: genera código C y utiliza GCC o Clang para compilar y enlazar el binario.
- **ASM**: genera instrucciones nativas para un target/ABI concreto y utiliza el ensamblador y enlazador correspondientes.

Ambos forman parte de la arquitectura final **frontend común → IR intermedia verificada de Vega → backends independientes**. La IR común completa está aprobada como destino arquitectónico, pero todavía no está implementada para ambos backends. El estado de transición se detalla más abajo.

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
- El CLI llama a `asm_codegen::generate_verified(&verified_module)`: ASM consume expresiones tipadas, operaciones y bloques del CFG verificado. No vuelve a bajar el AST ni usa la IR escalar histórica. `src/ir.rs` y el generador anterior se compilan solo para tests de regresión.
- La generación de programas C de producción consume exclusivamente la `ResourceSsaModule` canónica derivada del CFG frontend verificado. `generate_verified_with_resources` no recibe `Program` ni puede reconstruir ownership desde AST; el generador AST histórico está limitado a pruebas de regresión. La generación de cabeceras FFI sigue siendo una operación separada.
- `resource_c_codegen` solo admite el subconjunto que implementa de forma completa. C soporta `String` y el subconjunto Resource SSA `List[Int]`: literales, lectura/indexación, asignación indexada, `len`, `is_empty`, `push`, `pop`, `get`, `contains`, `clear`, `clone`, iteración y `match` de `Option[Int]`. El runtime conserva los IDs dinámicos y ejecuta el Drop propietario. `Map`, otros tipos de `List`, declaraciones de tipos, FFI y operaciones sin lowering completo se rechazan antes de emitir código; no existe fallback al generador AST. Esto no implica paridad con todo el soporte histórico C ni certificación global de destrucción para construcciones no probadas.
- La IR low-level SSA de `Module.functions` todavía no recibe el lowering de programas fuente. ASM consume el CFG frontend para su subconjunto escalar; C consume Resource SSA. Ambos siguen sin compartir todavía una IR low-level común.

El backend ASM sigue independiente de C y no realiza fallback. Las ampliaciones del backend C deben implementar operaciones y layouts directamente desde IR verificada, preservando los soportes existentes y rechazando las capacidades aún no implementadas, sin convertir el CFG a AST.

## Subconjunto inicial del backend ASM

El generador ASM consume `Module.frontend` y el CFG verificado de ownership, sin recorrer el AST. La etapa actual admite:

- valores `Int`, `Bool` y `Unit`;
- parámetros escalares de solo lectura, hasta seis argumentos, y llamadas directas entre funciones Vega;
- operaciones CFG `Declare`, `AssignLocal` y `Evaluate` sobre locales escalares; las asignaciones proyectadas se rechazan;
- suma, resta, multiplicación, comparaciones, operadores booleanos con cortocircuito y operadores unarios negación/no;
- terminadores CFG `Branch`, `Jump` y `Return`, que cubren `if/elif/else`, `while`, `break`, `continue` y retornos;
- `print(Int)` y `print(Bool)`.

El runtime mínimo de esta etapa usa `printf` de la libc para imprimir escalares. El backend emite instrucciones x86-64 directamente; no traduce a C ni usa el backend C como paso intermedio.

Se rechazan explícitamente Float, String/str, tipos propietarios, structs, enums, traits, impl, colecciones, imports, FFI, genéricos, async/await, closures, lambdas, terminadores `ForNext`, `Match`, `Try` y `Propagate`, Result/Option, vistas prestadas, parámetros `mut`/`own`, argumentos mutables, división y módulo. También se rechazan funciones sin retorno explícito en todos los caminos cuando su retorno no es Unit. El rechazo es preferible a una traducción incompleta.

## Seguridad y memoria

El frontend común comprueba tipos, contratos y ownership antes de llamar al backend, y el verificador de CFG comprueba de nuevo los estados y eventos de ownership. La ruta ASM admite solo escalares Copy almacenados en slots de pila; rechaza eventos `Move`, préstamos, `Drop` y proyecciones. No crea punteros Vega, buffers, handles, referencias ni recursos propietarios.

El backend rechaza cualquier tipo o instrucción que requiera préstamos, aliasing, movimientos, destrucción o administración dinámica que todavía no tenga lowering verificado. No se convierten tipos desconocidos a enteros/punteros, no se inventan layouts y no se generan stubs para APIs no soportadas. Nunca hay fallback automático de ASM a C.

El subconjunto escalar evita recursos heap y préstamos, pero no constituye certificación global de seguridad del backend. Cada ampliación hacia String, colecciones, structs/enums o FFI exigirá representación explícita en IR, reglas de destrucción y pruebas positivas/negativas bajo los backends correspondientes.

## Equivalencia entre backends y CI

Durante la transición, CI compila y ejecuta fixtures equivalentes mediante C y ASM para el subconjunto que ambos soportan y compara sus salidas y códigos de salida. También comprueba que ASM rechaza programas con características no implementadas —por ejemplo String— en vez de emitir código parcial o recurrir al backend C.

Cuando ambos backends consuman la IR semántica común, las pruebas diferenciales deberán ampliarse por familias de instrucciones y tipos. La equivalencia de comportamiento no sustituye las pruebas del verificador, ownership, destrucción, préstamos y diagnósticos negativos.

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
