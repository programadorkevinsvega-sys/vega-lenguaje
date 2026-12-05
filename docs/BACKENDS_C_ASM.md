# Backends de generación C y ensamblador de Vega

## Decisión de diseño

Vega tendrá dos backends seleccionables para generar programas nativos:

- **C**: backend existente y predeterminado. Genera C y lo compila/enlaza mediante GCC o Clang.
- **ASM**: backend nativo e independiente. Genera ensamblador para una arquitectura/ABI concreta y lo ensambla/enlaza mediante el driver correspondiente.

La selección del backend no cambia el lenguaje, el sistema de tipos ni las reglas de ownership. Lexer, parser, type checker y verificador de ownership se ejecutan antes de cualquiera de los generadores. Ningún backend puede omitir esos análisis ni relajar sus diagnósticos.

Esta etapa **no implementa self-hosting**. El compilador sigue escrito en Rust.

## Comandos

C es el backend predeterminado, por compatibilidad:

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

El uso explícito de `--backend=c` o `--backend=asm` evita la selección automática del backend Rust. Los programas que declaran `extern "Rust"` deben seguir por la ruta Rust nativa existente sin `--backend=c|asm`; no se convierten a C, ni se mezclan ABI. El backend ASM rechaza todos los bloques FFI en esta etapa. C y ASM tampoco se mezclan dentro de un mismo programa.

## Subconjunto inicial del backend ASM

El generador ASM consume una IR escalar tipada e independiente de C. En la primera iteración admite:

- valores `Int`, `Bool` y `Unit`;
- parámetros escalares de solo lectura, hasta seis argumentos, y llamadas directas entre funciones Vega;
- variables locales, asignaciones a variables declaradas `var`;
- suma, resta, multiplicación, comparaciones, operadores booleanos con cortocircuito y operadores unarios negación/no;
- `if/elif/else`, `while`, `break`, `continue` y retornos explícitos para funciones no-Unit;
- `print(Int)` y `print(Bool)`.

El runtime mínimo de esta etapa usa `printf` de la libc para imprimir escalares. El backend emite instrucciones x86-64 directamente; no traduce a C ni usa el backend C como paso intermedio.

Se rechazan explícitamente Float, String/str, tipos propietarios, structs, enums, traits, impl, colecciones, imports, FFI, genéricos, async/await, closures, lambdas, `for`, `match`, Result/Option, vistas prestadas, parámetros `mut`/ `own`, argumentos mutables, división y módulo. También se rechazan funciones sin retorno explícito en todos los caminos cuando su retorno no es Unit. El rechazo es preferible a una traducción incompleta.

## Seguridad y memoria

El frontend común comprueba tipos, contratos y ownership antes de llamar al backend. La IR ASM inicial solo puede contener escalares Copy almacenados en slots de pila. No crea punteros Vega, buffers, handles, referencias ni recursos propietarios. Por eso no introduce una representación alternativa de ownership ni un destructor que pueda omitir liberaciones.

El backend rechaza cualquier tipo o instrucción que requiera préstamos, aliasing, movimientos, destrucción o administración dinámica que todavía no tenga lowering verificado. No se convierten tipos desconocidos a enteros/punteros, no se inventan layouts y no se generan stubs para APIs no soportadas. Nunca hay fallback automático de ASM a C.

El subconjunto escalar evita recursos heap y préstamos, pero no constituye certificación global de seguridad del backend. Cada ampliación hacia String, colecciones, structs/enums o FFI exigirá representación explícita en IR, reglas de destrucción y pruebas positivas/negativas bajo ambos backends.

## IR y equivalencia entre backends

La nueva IR tipada es la frontera inicial que consume ASM. El backend C existente todavía genera desde el AST verificado; por tanto, **la migración del backend C a la IR compartida está pendiente**. No se debe describir todavía como una única IR ya utilizada por ambos generadores.

La arquitectura objetivo es un único frontend y una IR semántica común que preserve operaciones de ownership, préstamos, movimientos, destrucción, comprobaciones de límites y efectos. C y ASM deberán consumir esa IR. Hasta terminar esa migración, el verificador común es obligatorio y los dos backends se validan mediante fixtures equivalentes.

CI compila y ejecuta el mismo fixture escalar mediante C y ASM y compara sus salidas y códigos de salida. También comprueba que el backend ASM rechaza un programa con String, en vez de emitir código parcial o recurrir al C.

## Límites que permanecen separados

- La interoperabilidad Rust nativa sigue siendo una ruta Cargo/rustc independiente. ABI Rust no se reemplaza ni se emula con C o ASM.
- Los programas mixtos C/Rust continúan rechazados.
- Funciones Rust genéricas y async continúan rechazadas.
- Los panics Rust mantienen el comportamiento nativo y no se traducen automáticamente a errores Vega.
- C++ no se implementa en esta etapa.
- El self-hosting de Vega queda fuera del alcance actual.

## Criterio de avance

Un tipo u operación solo se incorpora al backend ASM cuando existe una representación de IR completa, una traducción x86-64 correcta, compatibilidad con la semántica y ownership de Vega, y pruebas de ejecución y rechazo. La ausencia de representación segura debe producir un error de compilación.
