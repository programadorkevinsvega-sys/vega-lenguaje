# Especificación general de interoperabilidad ABI de Vega

**Estado: especificación normativa de diseño; no implica que todos los backends estén implementados.**

Este documento define la arquitectura común para interoperar con bibliotecas nativas C, Rust y C++. Las reglas de seguridad y rendimiento obligatorias están en [REGLAS_FFI_C.md](REGLAS_FFI_C.md) (se conserva ese nombre por compatibilidad histórica, pero sus reglas se aplican a todos los ABI). La implementación C existente se describe en [FFI_C_ABI.md](FFI_C_ABI.md).

## 1. Objetivo y alcance

Vega tendrá tres backends de interoperabilidad de primera clase:

| Lenguaje de origen | ABI seleccionado | Estado en el repositorio |
|---|---|---|
| C | ABI C versionado de Vega | **Implementado: ABI v2** |
| Rust | ABI nativo de Rust, sujeto al toolchain y perfil compatibles | **Fundamento parcial: selector y detección de toolchain; puente/backend no implementados** |
| C++ | ABI nativo de la plataforma/toolchain C++ identificados | **Especificado; no implementado** |

«Primera clase» significa que el usuario declara el lenguaje de la biblioteca en el contrato extern y Vega se ocupa de generar, compilar, validar y enlazar la integración. No significa que Rust o C++ tengan una ABI universal, estable o intercambiable entre compiladores.

La interoperabilidad nativa no debe depender de que el usuario escriba manualmente una fachada C. Vega podrá generar puentes de implementación en Rust o C++ y compilarlos con el toolchain correspondiente. Esos puentes son artefactos administrados por el compilador, no adaptadores manuales que deban formar parte del código de aplicación.

## 2. Qué significa «ABI nativo»

Un ABI define la frontera binaria: convenciones de llamada, representación y alineación de datos, nombres de símbolos, manejo de errores/unwinding y reglas de runtime.

Hay diferencias importantes entre los tres lenguajes:

- **C:** Vega mantiene un ABI propio, explícito y versionado. La versión implementada actualmente es la 2.
- **Rust:** extern "Rust" identifica la convención nativa de Rust, pero la documentación oficial de Rust declara que no ofrece garantías de estabilidad. No debe tratarse como un ABI portable entre versiones de rustc, destinos o perfiles. extern "C" en Rust es la ABI C, no la ABI nativa Rust. Referencia: [Rust Reference — External blocks / ABI](https://doc.rust-lang.org/reference/items/external-blocks.html).
- **C++:** el estándar del lenguaje C++ no define un único ABI binario universal. La ABI depende de la plataforma y de la implementación. Entre las familias usadas están Itanium C++ ABI en muchos entornos GCC/Clang y la ABI de MSVC en Windows. No se debe asumir compatibilidad binaria solo porque dos compiladores acepten el mismo código fuente. Referencia: [Itanium C++ ABI — Introduction](https://itanium-cxx-abi.github.io/cxx-abi/abi.html).

Por tanto, la selección de ABI debe quedar explícita y verificarse contra el artefacto real. Si Vega no puede demostrar que la biblioteca y el puente usan un perfil compatible, debe detener la compilación con un diagnóstico; nunca debe degradar silenciosamente a C ni adivinar la ABI.

## 3. Arquitectura común obligatoria

Los tres backends compartirán el mismo modelo semántico. No se permiten tres verificadores de ownership diferentes.

~~~text
Declaración extern + metadatos de biblioteca
                  |
                  v
       Resolución de símbolos y tipos
                  |
                  v
       Contrato FFI intermedio común
                  |
                  v
       Verificador común de Vega
       tipos · ownership · préstamos
       aliasing · vida útil · errores
                  |
          +-------+-------+
          |       |       |
          v       v       v
        ABI C  ABI Rust ABI C++
          |       |       |
          v       v       v
       backend  puente   puente
          |     Rust     C++
          +-------+-------+
                  |
                  v
          enlace del programa
~~~

El contrato FFI intermedio común debe conservar, como mínimo:

- lenguaje y perfil ABI seleccionado;
- módulo, tipo, símbolo y firma exacta;
- tipos de parámetros y retorno;
- modo de cada parámetro y del receptor: lectura, préstamo mutable o transferencia own;
- nulabilidad, layout, alineación y reglas de validez aplicables;
- ownership inicial y final, asignador y destructor;
- duración de cada préstamo y restricciones de aliasing;
- protocolo de errores y comportamiento ante panic/excepciones;
- requisitos de toolchain, runtime, destino y enlace.

El parser, type checker y checker de ownership validan el contrato una sola vez. Cada backend hace una segunda validación de las restricciones específicas de su ABI y rechaza lo que no pueda representar. Una validación del backend no puede relajar ni reinterpretar una regla aceptada por el núcleo.

### 3.1 Puentes generados por Vega

Cuando el ABI de un lenguaje requiera que su propio compilador resuelva detalles de nombres, layout, templates, métodos o llamadas, Vega generará código puente en ese lenguaje y lo compilará automáticamente con el toolchain declarado.

- El puente Rust será generado y compilado por rustc/Cargo.
- El puente C++ será generado y compilado por el compilador C++ seleccionado.
- El puente debe ser reproducible, derivado únicamente del contrato declarado y de los metadatos de la biblioteca.
- El usuario no tendrá que escribir una fachada C ni implementar manualmente la conversión de cada llamada.
- El puente no podrá ocultar una firma ambigua, inferir ownership ni convertir tipos sin una regla explícita.
- Los símbolos y las convenciones internas del puente son detalles privados de implementación de Vega; no se presentan como ABI público estable entre versiones del compilador.

El backend C actual continúa usando la ABI C v2 descrita en [FFI_C_ABI.md](FFI_C_ABI.md).

## 4. Forma de las declaraciones

La forma siguiente ilustra el objetivo de diseño. El parser actual admite la selección `extern "Rust"`; el frontend aplica los contratos compartidos, pero el puente y el backend de llamadas Rust aún no existen. La declaración `extern "C++"` sigue siendo solo diseño y el parser la rechaza:

~~~vega
import regex

extern "Rust" regex:
    type Regex
    fn compile(pattern: String) -> Result[regex.Regex, Error]
    fn is_match(self: read regex.Regex, text: String) -> Bool
    fn drop(self: own regex.Regex)

import geometry

extern "C++" geometry:
    type Shape
    fn create_circle(radius: Float) -> Result[geometry.Shape, Error]
    fn area(self: read geometry.Shape) -> Float
    fn destroy(self: own geometry.Shape)
~~~

La sintaxis `extern "Rust" modulo:` ya está reconocida por el parser y se conserva `extern modulo:` como alias histórico del ABI C. También se acepta `extern "C" modulo:`; otros selectores, incluido `"C++"`, se rechazan. Aceptar la declaración no habilita su codegen: el backend C debe rechazar un módulo Rust hasta que exista el puente generado.

No se debe cambiar el significado de los modos existentes de Vega para acomodar una biblioteca externa.

## 5. Semántica común de tipos y ownership

### 5.1 read: préstamo de solo lectura

- Es temporal y dura únicamente durante la llamada, salvo que el lenguaje anfitrión permita representar y verificar explícitamente una vida útil más larga.
- La biblioteca no puede modificar, liberar, almacenar, retener, transferir ni utilizar el valor después de que termine el préstamo.
- La representación ABI no puede exponer una bandera, capacidad o destructor de propietario.
- Una vista debe exponer solamente los datos necesarios para leer. Para strings, la representación C actual es lg_str_view { const char *ptr; int64_t len; }.
- La palabra const, una referencia inmutable o una anotación de documentación no prueban por sí solas que el préstamo no escape. El puente debe restringir la operación al alcance declarado.
- Si la ABI no puede representar el préstamo con estas propiedades, se rechaza.

### 5.2 mut: préstamo mutable exclusivo

- Debe existir acceso mutable exclusivo durante toda la llamada.
- No puede haber alias de lectura/escritura incompatibles ni accesos concurrentes.
- No transfiere ownership ni autoriza a destruir el recurso.
- Cualquier operación que reemplace un recurso debe tener una transición de propiedad y destrucción explícita.
- Si el backend no puede conservar las invariantes del tipo y la exclusividad, debe rechazar el parámetro.

### 5.3 own: transferencia

- Transfiere un único propietario antes de la llamada. Vega invalida el uso del valor movido.
- La firma identifica quién destruye el recurso, con qué runtime/asignador y en qué rutas de éxito y error.
- La destrucción ocurre exactamente una vez.
- Una transferencia de vuelta requiere un retorno propietario explícito.
- Nunca se mezclan asignadores, runtimes o destructores incompatibles.

### 5.4 Tipos y layouts

- Los escalares solo se pasan directamente cuando tamaño, signo, representación, alineación y convención de llamada coinciden.
- Los tipos compuestos se consideran opacos por defecto, salvo que el backend pueda comprobar su representación y todas sus invariantes.
- Tipos dinámicos, fat pointers, referencias, slices, closures, trait objects, vtables, templates y tipos genéricos no se reinterpretan como tipos Vega por similitud superficial.
- Los tipos que contienen recursos se pasan mediante handles opacos o conversiones explícitas cuya propiedad esté definida.
- No se exponen directamente layouts privados del runtime Vega ni se asume que dos tipos llamados igual tienen igual representación.

## 6. Requisitos específicos del ABI Rust

### 6.1 Selección y compatibilidad

El ABI nativo Rust (extern "Rust") no ofrece garantías de estabilidad. En consecuencia, la primera implementación deberá ser conservadora y requerir un perfil de compilación identificable y reproducible, que incluya como mínimo:

- versión completa de rustc y su commit/identificador cuando esté disponible;
- target triple;
- versión de Cargo y edición/configuración del crate cuando afecte la compilación;
- perfil y opciones relevantes de compilación;
- estrategia de panic (unwind o abort);
- versiones/features de las dependencias y el Cargo.lock;
- metadatos o manifiesto del puente que identifique firmas y tipos importados.

Una actualización del toolchain, del target, de opciones que afecten a la ABI o de las dependencias debe invalidar la compatibilidad almacenada y provocar la regeneración y revalidación del puente. No se promete compatibilidad de un binario Rust nativo entre versiones distintas de rustc.

### 6.2 Representación y recursos

- Los tipos Rust con layout no especificado no se reinterpretan como structs Vega ni se copian mediante una estructura inventada.
- Los tipos complejos (String, Vec<T>, Box<T>, mapas, closures, trait objects y similares) se tratan como recursos opacos o se convierten mediante operaciones explícitas generadas en Rust.
- repr(C) y repr(transparent) solo permiten considerar un layout cuando se verifican todos los campos, restricciones y tipos anidados requeridos. No hacen que ownership o lifetimes se conviertan automáticamente en seguros.
- Las referencias y lifetimes de Rust deben corresponder con los modos y duraciones de préstamo de Vega. El puente no puede extender la vida útil ni almacenar una referencia ligada a una llamada.
- La destrucción de recursos se ejecuta en el lado Rust que los creó, mediante el destructor asociado. Vega no llama a free sobre memoria administrada por Rust.
- No se permite invocar directamente símbolos privados o nombres mangled inferidos. El puente debe resolver las funciones mediante la información de compilación del propio toolchain Rust.

### 6.3 Panic y errores

Un panic Rust no debe cruzar hacia Vega como si fuera un retorno normal. El puente debe capturarlo y convertirlo a un error Vega solo cuando el crate se compile con una estrategia compatible y el contrato defina esa conversión. Con panic=abort, no se promete recuperación: el contrato debe declarar el comportamiento fatal o rechazar operaciones que requieran recuperación. No se permite continuar usando recursos cuyo estado quede indeterminado tras un panic.

### 6.4 Primera etapa implementada: selector y detección de toolchain

El AST conserva el ABI elegido en cada `ExternDecl`. La sintaxis `extern "Rust" modulo:` selecciona Rust; `extern "C" modulo:` y la sintaxis histórica `extern modulo:` seleccionan C. El parser rechaza selectores desconocidos.

El comando `vega --rust-toolchain` resuelve `RUSTC`/`CARGO` (o `--rustc`/`--cargo`), consulta `rustc -vV`, verifica el target host y que exista su directorio de biblioteca estándar, y consulta `cargo --version`. El hash de commit de rustc se registra solo si el toolchain proporciona un valor conocido. `VEGA_RUST_PANIC_STRATEGY` admite `unwind` o `abort` como política solicitada para un futuro puente.

Este comando es una sonda de herramientas, no un manifiesto Rust ni una prueba de compatibilidad de una biblioteca. Todavía no inspecciona el `Cargo.toml` de una dependencia, `Cargo.lock`, features, perfil real del artefacto, target cruzado, estrategia panic efectiva ni identidad/hash del binario. La edición 2021 mostrada es la edición reservada para el código puente generado, no una inferencia sobre la edición de la biblioteca importada.

El frontend puede validar una declaración Rust usando los contratos de tipos y ownership comunes. El codegen C rechaza explícitamente el bloque Rust para impedir que sus símbolos se emitan como si fueran símbolos C. El sellador del manifiesto C v2 también rechaza bloques Rust. No existe todavía generación/compilación del puente, representación de handles Rust, marshaling de strings, traducción de panic/errores ni enlace de bibliotecas Rust.

## 7. Requisitos específicos del ABI C++

### 7.1 Selección y compatibilidad

Cada biblioteca C++ debe identificar su perfil ABI concreto. Como mínimo, los metadatos de compilación deben incluir:

- target triple y plataforma;
- familia y versión del compilador C++;
- familia ABI correspondiente (por ejemplo, Itanium o MSVC);
- versión/ABI de la biblioteca estándar C++ usada;
- estándar C++ seleccionado;
- opciones que afecten a layout, excepciones, RTTI, visibilidad y convención de llamada;
- macros, include paths y dependencias necesarias para procesar las declaraciones;
- runtime C++ y opciones de enlace requeridas.

Vega no debe considerar compatible una biblioteca únicamente por compartir plataforma, extensión de archivo o compilador nominal. La matriz de compatibilidad debe ser explícita y comprobable.

### 7.2 Clases, métodos y layouts

- Las clases C++ son opacas por defecto; su layout, base classes, vptr y vtables no se reconstruyen a mano.
- El puente generado C++ debe usar declaraciones reales procesadas por el compilador seleccionado para resolver nombres, sobrecargas, constructores, destructores, herencia y métodos virtuales.
- Una sobrecarga debe resolverse mediante una firma explícita y única. Si hay ambigüedad, se rechaza.
- Las plantillas solo se admiten cuando el puente puede instanciar una especialización concreta con los argumentos y restricciones declarados.
- Los tipos de biblioteca estándar C++ (std::string, std::vector, contenedores, smart pointers y similares) son opacos o requieren conversiones explícitas. No se reinterpretan por layout.
- Los destructores se ejecutan en el runtime y mediante el compilador compatibles con la biblioteca que creó el objeto.
- RTTI y despacho virtual requieren un contrato explícito; no se inventan ni se emulan vtables en el backend Vega.

### 7.3 Excepciones y errores

Ninguna excepción C++ puede escapar de un puente hacia Vega como si fuera un valor normal. El puente debe capturarla dentro del mismo entorno C++ compatible y convertirla al tipo de error declarado. Si no existe conversión definida para todas las excepciones permitidas, la operación se rechaza o el proceso termina de forma explícitamente documentada. Nunca se permite que una excepción cruce una frontera ABI incompatible.

## 8. Callbacks, asincronía, concurrencia y reentrada

Callbacks retenidos, closures, async/futures, cancelación, reentrada y acceso multihilo requieren contratos adicionales para:

- propietario del callback y del contexto asociado;
- duración del callback y de cada préstamo;
- reglas de cancelación y destrucción;
- hilo permitido y sincronización;
- seguridad de reentrada en el runtime y en los objetos;
- propagación de errores, panic y excepciones;
- comportamiento ante finalización tardía o cierre del runtime.

No se habilitan por el mero hecho de que el lenguaje externo tenga esa característica. Sin contrato completo y pruebas de integración, el backend debe rechazarlas. No se transforma silenciosamente una operación asíncrona en una llamada síncrona.

## 9. Versionado, manifiestos y reproducibilidad

Cada importación nativa debe tener un manifiesto verificable que identifique biblioteca, ABI, perfil, destino, toolchain, firmas y requisitos de enlace.

- El ABI C mantiene su versión explícita; actualmente es la 2.
- Para Rust y C++ se debe registrar un fingerprint del perfil (lenguaje, ABI, target, toolchain y opciones relevantes). No se reutiliza un número de versión C como si garantizara compatibilidad Rust o C++.
- Los cambios incompatibles de firma, layout, ownership, destructor, calling convention o política de errores invalidan el manifiesto y requieren regeneración/recompilación.
- Los artefactos puente deben poder reconstruirse de manera reproducible desde fuentes, manifiestos y toolchains declarados.
- El compilador debe fallar ante manifiestos faltantes, incompletos o incompatibles. No debe inferir una ABI a partir de nombres o de la biblioteca estándar instalada.

### 9.1 Formato de manifiesto FFI v1

El archivo de manifiesto es JSON UTF-8, con campos desconocidos rechazados. La versión inicial del esquema es 1. No se debe reutilizar el número del esquema como versión de un ABI nativo.

| Campo | Contenido y regla |
|---|---|
| schema_version | Debe ser 1 para este verificador. |
| library | name, module (opcional; por defecto name), version, kind (static/shared) y artifact opcional. |
| abi | language (actualmente solo c), profile y version. El ABI C activo es vega-c v2. Rust/C++ no forman parte del esquema implementado. |
| target | target triple exacto del artefacto. |
| toolchain | compiler, version y host obligatorios; options ABI ordenadas. El esquema implementado solo contiene los metadatos del toolchain C. |
| interface | symbols y types: firmas, receptor, modos read/mut/own, retorno, representación, ownership, campos y destructores. |
| link | libraries, search_paths y arguments. Son metadatos; validar el manifiesto no ejecuta argumentos del linker. |
| fingerprint | SHA-256 del manifiesto tipado con fingerprint vacío. Detecta alteraciones de metadatos, pero no autentica al proveedor. |

El campo toolchain.host identifica el host del compilador y target.triple el destino del artefacto; pueden ser distintos en compilación cruzada. toolchain.options se compara como secuencia ordenada porque el orden de algunas opciones modifica el resultado.

El esquema y el validador v1 implementados aceptan exclusivamente `language: c`, `profile: vega-c` y ABI version 2, con GCC o Clang. La sonda de `rustc`/Cargo no amplía el esquema: todavía no hay campos de manifiesto para Rust. C++ también permanece fuera del esquema.

El manifiesto describe los contratos, pero no inspecciona por sí solo el contenido binario de artifact, ni calcula el hash de la biblioteca. Tampoco demuestra que la biblioteca respete sus declaraciones. El fingerprint es un checksum de metadatos, no una firma digital o mecanismo de confianza.

### 9.2 Sellado y comprobación

Un manifiesto nuevo puede omitir fingerprint. Se sella y valida estructuralmente con:

~~~sh
vega --seal-ffi-manifest mathkit.draft.json programa.lang > mathkit.ffi.json
~~~

El comando no sobrescribe el borrador: imprime el JSON sellado por stdout. Deriva automáticamente interface desde el bloque extern del programa Vega, identifica el módulo mediante library.module (o library.name), detecta el toolchain C y rellena target, host, compilador, versión y opciones ABI antes de calcular el fingerprint. Rechaza firmas, campos o contratos de recursos inválidos.

El mismo programa Vega es la fuente de verdad al comprobarlo:

~~~sh
vega --check-ffi-manifest mathkit.ffi.json programa.lang
~~~

El CLI vuelve a derivar la interfaz desde el AST y la compara exactamente con el manifiesto: símbolos C, firmas, receptores, modos de parámetros, retornos, ownership, tipos, representaciones, campos y destructores. Después resuelve el compilador activo mediante --cc o la variable de entorno CC (por defecto cc), consulta su identidad/versión y target con el propio driver, identifica el host y compara esos datos con el manifiesto. El perfil C usa además VEGA_C_ABI_OPTIONS para declarar opciones que pueden afectar al ABI; esas mismas opciones se aplican al compilar C generado por Vega.

El resolver actual reconoce GCC y Clang y usa sus consultas --version, -v y -dumpmachine. Un compilador no reconocido, una versión no interpretable o un target no verificable produce un error, no una suposición. --cc permite seleccionar otro ejecutable compatible sin repetir manualmente su versión o target.

El parser AST rechaza la verificación automática de funciones externas genéricas por ahora, porque sus nombres C dependen de especializaciones concretas. Las llamadas genéricas siguen sujetas a los límites del backend; la verificación del manifiesto requiere firmas concretas. El verificador no calcula todavía el hash del archivo binario ni demuestra que la biblioteca respete el contrato: el fingerprint autentica los metadatos contra cambios accidentales, no al proveedor.

## 10. Pruebas y condiciones de aceptación

El backend C activo tiene pruebas positivas y negativas ejecutadas con el toolchain C real. Para Rust, CI comprueba el parseo del selector, la sonda de toolchain y el rechazo explícito del backend C; todavía no compila ni ejecuta un puente Rust. Las pruebas de integración Rust y C++ seguirán siendo suites separadas por backend.

1. Pruebas de parser, resolución, firmas, modos, tipos, movimientos y aliasing.
2. Pruebas negativas de ABI/target/toolchain incompatible y metadatos incompletos.
3. Compilación y ejecución de una biblioteca C real con su adaptador y cabecera generada; los puentes Rust/C++ quedan fuera del alcance actual.
4. Pruebas de ownership para recursos opacos, transferencias, destrucción exacta y rutas de error.
5. Pruebas de préstamo para demostrar que el puente no retiene ni libera valores prestados.
6. Las pruebas de panic Rust o excepciones C++ solo se añadirán cuando esos backends sean objeto de una implementación futura.
7. ASan/UBSan y TSan cuando apliquen; estas herramientas solo cubren caminos ejecutados.
8. Fuzzing de declaraciones/manifiestos y pruebas diferenciales cuando se cambie el parser o el lowering.
9. Pruebas reproducibles de enlace, runtime, compatibilidad y rendimiento.
10. CI completo con la matriz de toolchains/targets declarada. Ningún backend puede marcarse como soportado solo porque compila el código Vega o genera un stub.

## 11. Estado de implementación y criterio de avance

- **C:** implementado mediante ABI C v2. Su representación y límites actuales están en [FFI_C_ABI.md](FFI_C_ABI.md).
- **Manifiesto ABI C v1:** el esquema JSON, parser estricto, fingerprint SHA-256, validación estructural y comparación de interfaz derivada del AST están implementados en `src/ffi_manifest.rs`. `--seal-ffi-manifest` recibe un borrador y un programa Vega; `--check-ffi-manifest` recibe el manifiesto y el mismo programa. La CLI resuelve GCC/Clang real a través de `CC`/`--cc`, `--version`, `-v` y `-dumpmachine`, y compara versión, host, target, perfil y opciones ABI. El build C usa ese mismo resolver.
- **Límites actuales del manifiesto C:** solo se acepta C ABI v2. El resolver inicial reconoce GCC y Clang. No verifica el hash/contenido del binario de la biblioteca ni prueba que cumpla el contrato. La verificación automática de manifiesto rechaza funciones externas genéricas hasta disponer de su conjunto real de especializaciones.
- **Rust:** existe una base parcial: selector explícito en AST/parser, sonda de `rustc`/Cargo y rechazos defensivos en el backend C y el manifiesto C. Todavía no existe manifiesto Rust, puente generado, compilación de crates, marshaling, runtime de handles ni enlace Rust. No declarar el ABI Rust como soportado.
- **C++:** continúa solo como diseño. No existe selector/parser, resolver, puente, backend ni pruebas de integración.

El siguiente avance del ABI Rust será definir y validar un manifiesto Rust tipado contra un crate y su `Cargo.lock`, y después generar un puente mínimo para tipos escalares y handles opacos. Ese puente deberá compilarse y enlazarse con `rustc`/Cargo reales y demostrar transferencia `own`, préstamos `read`/`mut`, destrucción en el lado Rust y política de panic mediante fixtures positivos y negativos. C++ seguirá pendiente.

**Regla final:** tres backends no significan tres modelos de memoria. Vega conserva un único modelo de seguridad y cada ABI debe demostrar cómo lo representa. Una capacidad imposible de verificar se rechaza; nunca se relajan las garantías para obtener compatibilidad.