# Especificación general de interoperabilidad ABI de Vega

**Estado: especificación normativa de diseño; no implica que todos los backends estén implementados.**

Este documento define la arquitectura común para interoperar con bibliotecas nativas C, Rust y C++. Las reglas de seguridad y rendimiento obligatorias están en [REGLAS_FFI_C.md](REGLAS_FFI_C.md) (se conserva ese nombre por compatibilidad histórica, pero sus reglas se aplican a todos los ABI). La implementación C existente se describe en [FFI_C_ABI.md](FFI_C_ABI.md).

## 1. Objetivo y alcance

Vega tendrá tres backends de interoperabilidad de primera clase:

| Lenguaje de origen | ABI seleccionado | Estado en el repositorio |
|---|---|---|
| C | ABI C versionado de Vega | **Implementado: ABI v2** |
| Rust | ABI nativo de Rust, compilado mediante Cargo con el mismo toolchain que las dependencias | **Implementación inicial: backend nativo, manifiesto Cargo y pruebas de escalares/handles** |
| C++ | ABI nativo de la plataforma/toolchain C++ identificados | **Especificado; no implementado** |

«Primera clase» significa que el usuario declara el lenguaje de la biblioteca en el contrato extern y Vega se ocupa de generar, compilar, validar y enlazar la integración. No significa que Rust o C++ tengan una ABI universal, estable o intercambiable entre compiladores.

La interoperabilidad nativa no debe depender de que el usuario escriba manualmente una fachada C. Para Rust, Vega genera una unidad de compilación Rust dentro del paquete Cargo seleccionado; esa unidad invoca directamente funciones y métodos Rust, y Cargo compila el programa generado y sus dependencias. No se inserta una capa `extern "C"` entre llamadas Rust. Para C++ podrán generarse unidades nativas C++ con el compilador correspondiente.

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
       backend backend  backend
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

Cuando el ABI de un lenguaje requiera que su propio compilador resuelva detalles de nombres, tipos, métodos o llamadas, Vega generará código en ese lenguaje y lo compilará automáticamente.

- Para Rust, la unidad generada contiene llamadas Rust ordinarias a paths públicos de los crates Cargo; no crea wrappers `extern "C"`.
- Para C++, podrán generarse unidades C++ con el compilador seleccionado.
- El código generado debe ser reproducible desde el contrato y los metadatos.
- El usuario no tendrá que escribir una fachada C ni convertir manualmente cada llamada.
- El backend no podrá ocultar una firma ambigua, inferir ownership ni convertir tipos sin una regla explícita.

El backend C actual continúa usando la ABI C v2 descrita en [FFI_C_ABI.md](FFI_C_ABI.md).

## 4. Forma de las declaraciones

La forma siguiente ilustra el objetivo de diseño. `extern "Rust"` selecciona el backend Rust nativo implementado en su subconjunto inicial. Las funciones y métodos se resuelven como paths Rust y se comprueban al compilar con Cargo. La declaración `extern "C++"` sigue siendo solo diseño y el parser la rechaza:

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

La sintaxis `extern "Rust" modulo:` selecciona el backend Rust nativo; `extern "C" modulo:` y la forma histórica `extern modulo:` seleccionan C. Otros selectores, incluido `"C++"`, se rechazan. El backend C rechaza bloques Rust; para compilarlos se usa `--build`, que genera código Rust y lo compila con Cargo. `--emit-rust` permite inspeccionar el fuente nativo generado.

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
- Las referencias Rust se generan como `&T` para `read` y `&mut T` para `mut`; `own` genera una transferencia por movimiento. `rustc` comprueba préstamos, aliasing y mutabilidad en las llamadas nativas generadas.
- Los tipos externos opacos no exponen su layout a Vega: el código generado usa el tipo Rust real, y su destructor `Drop` sigue siendo responsabilidad de Rust. Vega no llama a `free` ni interpreta punteros.
- No se invocan símbolos mangled manualmente ni se adivinan nombres binarios. La resolución se hace mediante paths Rust públicos de los crates Cargo; Cargo/rustc compilan caller y dependencias bajo el toolchain seleccionado.

### 6.3 Panic y errores

En el backend Rust inicial, el programa Vega se compila como un binario Rust y las dependencias se compilan dentro de la misma invocación de Cargo. No hay frontera C a través de la que un panic deba convertirse o atravesar un thunk. Se conserva el comportamiento normal de panic del binario Rust; la traducción a errores Vega, la interoperabilidad mixta C/Rust y la personalización de `panic=abort` no forman parte de esta etapa.

### 6.4 Backend Rust nativo: tipos, préstamos y errores

El AST conserva el ABI seleccionado por cada `ExternDecl`. `extern "Rust"` selecciona Rust nativo; `extern "C"` y la sintaxis histórica `extern modulo:` seleccionan C. El backend C rechaza explícitamente los bloques Rust. El backend Rust emite llamadas Rust ordinarias a paths públicos de los crates Cargo. No declara símbolos Rust desde C, no genera thunks `extern "C"` y no intenta enlazar nombres mangled de bibliotecas precompiladas.

El comando `vega --rust-toolchain` identifica `rustc` y Cargo. `vega --emit-rust programa.lang` muestra el fuente Rust generado. `vega --build --cargo-manifest ruta/Cargo.toml -o ejecutable programa.lang` valida el grafo con `cargo metadata --locked` y compila el caller generado junto con sus dependencias mediante `cargo build --locked --target <host-de-rustc>`. Si no se especifica manifiesto, Vega busca `Cargo.toml` desde el directorio del programa hacia sus directorios padres. Requiere un paquete Cargo compilable (no solo workspace virtual), `Cargo.lock` existente y target binario automático habilitado; la primera etapa compila en el host detectado y perfil `dev`.

**Representación de strings:**

- `String` es propietario. Un retorno `String` se recibe como un valor Rust propietario; su liberación ocurre mediante `Drop` normal. No hay conversión a `char *` ni asignador compartido con C.
- Parámetro `String` en `read` se llama como `&str`, sin transferir propiedad ni copiar el buffer. El literal Vega también se crea como `String` cuando el contexto requiere propiedad.
- Parámetro `String` en `mut` se llama como `&mut String`; debe existir exclusividad durante toda la llamada.
- Parámetro `String` en `own` mueve el `String` completo al crate Rust. El uso posterior del binding queda rechazado por el checker común.
- `str` es una vista no propietaria y solo se admite como `read`. Una función Rust que retorna `&str` se declara con `-> str from nombre_param` o `-> str from self`; el origen debe ser un parámetro/receptor `read`. Vega conserva el préstamo hasta el último uso de la vista. Si se intenta mutar o mover el origen antes de ese punto, el checker lo rechaza. Rust recibe y devuelve referencias reales, y `rustc` comprueba que la referencia devuelta no exceda el lifetime inferido de la firma llamada.
- No se permite almacenar una vista en un campo/contenedor propietario, moverla con `own`, pasarla como `mut`, ni devolverla sin `from`. Una vista solo puede escapar de la llamada cuando el origen esté expresado en el contrato y el análisis de préstamos pueda conservarlo.

**Result y propagación de errores:**

- `Result[T, E]` se emite como `Result<T, E>` con ambos tipos comprobados recursivamente. Las vistas no se admiten anidadas en `Result` ni en otros contenedores propietarios.
- El operador `?` del backend Rust solo admite `Result[T, E]` y requiere que el programa Vega declare `fn main() -> Result[Unit, E]`. Se genera el operador Rust nativo; no se transforma en un retorno C ni se pierde el error.
- Cuando el error de origen y el error de destino son tipos externos opacos declarados en bloques `extern "Rust"`, el typechecker deja la prueba de conversión a `rustc`. Cargo debe compilar el `? ` real y, por tanto, verificar un `From<ErrorOrigen> for ErrorDestino` válido. Para otros tipos continúa exigiéndose la conversión `From` demostrada por Vega. No se acepta una conversión por el mero hecho de que las firmas declaren dos tipos.
- El tipo de error de `main` debe satisfacer los requisitos de Rust para `Termination` (incluido `Debug`); esta compatibilidad se comprueba con `rustc`. Los panics mantienen el comportamiento nativo de Rust; aún no se traducen a errores Vega ni se capturan de forma automática.

Los handles externos siguen siendo opacos: `read` se genera como préstamo compartido, `mut` como préstamo mutable exclusivo y `own` como movimiento. El tipo concreto se conserva en el código generado y su `Drop` se ejecuta en Rust. CI usa una biblioteca Rust real para verificar strings prestados, modificación y transferencia de `String`, `Result`, conversión `From`, propagación de error y rechazo de mutación del origen mientras una vista sigue viva.

**Compatibilidad del ABI:** el ABI nativo `extern "Rust"` no es estable entre versiones de `rustc`, targets, perfiles o configuraciones. Vega no asume que un `.rlib`, dylib o símbolo generado por una versión pueda enlazarse de forma compatible con otra. En esta arquitectura el programa Vega se compila como fuente Rust dentro del mismo paquete Cargo y en la misma invocación que sus dependencias, con el mismo toolchain. El manifiesto liga la interfaz a la versión/commit de `rustc`, host, Cargo, lockfile, metadata, features, archivos de configuración y variables de compilación registradas. Cualquier cambio de esas entradas cambia el fingerprint y obliga a regenerar/compilar. No es una promesa de estabilidad binaria: es una compilación de fuente controlada por toolchain.

### 6.5 Límites iniciales con rechazo obligatorio

La primera etapa no debe aceptar ni simular capacidades que todavía no tengan una representación y un contrato verificables:

- **Funciones y métodos genéricos Rust:** se rechazan en el backend, aunque una llamada concreta parezca permitir monomorfización. No se infieren especializaciones ni se generan instancias implícitas.
- **Funciones Rust asíncronas:** cualquier firma async declarada en extern "Rust" se rechaza. Tampoco se permite transformar una llamada asíncrona en una llamada bloqueante; el backend no implementa Future, ejecutores ni cancelación.
- **Programas mixtos C/Rust:** se rechazan los programas que declaren ambos ABI. --emit-rust no interpreta bloques C como Rust y el backend C no emite bloques Rust. No se enlazan dos backends automáticamente ni se inventa una frontera C para las llamadas Rust.
- **Panic a errores Vega:** no hay captura ni traducción automática de panic a Error o Result. Un panic conserva el comportamiento nativo del binario Rust y la estrategia de panic del perfil compilado. El operador ? solo propaga un Result que la función Rust haya devuelto explícitamente; no captura panics.

Estos rechazos deben conservar diagnósticos concretos y pruebas negativas en CI. La prueba de panic debe ejecutar una dependencia Rust que provoque deliberadamente un panic y comprobar que el proceso termina con el diagnóstico nativo, en lugar de aceptar un Err Vega inventado por el compilador.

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

### 9.3 Manifiesto de ABI Rust nativo

El manifiesto Rust se genera desde el AST Vega y el metadata real de Cargo; no reutiliza el esquema C ABI v2. Su esquema es `vega.rust-abi-manifest`, versión 1. Se guarda en `target/vega/rust-manifests/<fingerprint>.json` e incluye:

- identidad y edición del paquete Cargo, rutas de manifiesto/workspace;
- SHA-256 de `Cargo.toml`, `Cargo.lock`, salida de `cargo metadata` y unidad Rust generada;
- fingerprint del árbol de archivos de todos los crates locales de ruta que aparecen en el grafo resuelto (excluyendo solo `.git` y `target`), porque Cargo.lock no contiene hashes de contenido para dependencias `path`;
- archivos `.cargo/config`/`.cargo/config.toml` encontrados en los ancestros relevantes, directorio de trabajo y Cargo home;
- huellas de variables de compilación relevantes (`RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `RUSTC`, wrappers, panic profile, target y target dir);
- versión y commit de `rustc`, target host fijado explícitamente y versión de Cargo;
- dependencia normal de cada módulo `extern "Rust"`, package id, versión, fuente y features activas;
- tipos externos opacos, parámetros y retornos recursivos (incluidos argumentos de `Result`), modos `read`/`mut`/`own`, receptores, `from` y genéricos;
- fingerprint SHA-256 sobre el documento tipado sin ese campo.

`cargo metadata --locked` y `cargo build --locked --target <host>` requieren que la resolución respete el lockfile y compilan para el target que devolvió `rustc -vV`. El fingerprint detecta cambios en las entradas recogidas; no autentica al proveedor ni demuestra la seguridad semántica de una biblioteca. No promete que artefactos Rust precompilados sean compatibles entre toolchains: el caller y sus crates se vuelven a compilar juntos con el toolchain registrado.

La dependencia Cargo debe ser una dependencia normal (no solo dev/build) bajo el alias coincidente con el primer segmento del módulo. Para `extern "Rust" rust_math:`, la unidad generada resuelve `rust_math::...`; Cargo.toml debe declarar ese alias, incluso cuando el package se renombre mediante `package = "..." `.

## 10. Pruebas y condiciones de aceptación

El backend C activo tiene pruebas positivas y negativas ejecutadas con el toolchain C real. Para Rust, CI compila y ejecuta un crate real con llamadas nativas directas, escalares, handles opacos, strings propietarios, vistas `str` con `from`, `Result`, conversión `From`, propagación de `?`, `read`/`mut`/`own`, `Drop` y pruebas negativas de mutación con préstamos activos. C++ continúa siendo una suite futura separada.

1. Pruebas de parser, resolución, firmas, modos, tipos, movimientos y aliasing.
2. Pruebas negativas de ABI/target/toolchain incompatible y metadatos incompletos.
3. Compilación y ejecución de una biblioteca C real con su adaptador y cabecera, y de un crate Rust real compilado con Cargo y el backend nativo.
4. Pruebas de ownership para recursos opacos, transferencias y destrucción exacta.
5. Pruebas de préstamo para demostrar que read/mut no transfieren ni destruyen valores y que referencias no escapan de la llamada.
6. Las pruebas de panic C/Rust y excepciones C++ deben corresponder a la frontera realmente utilizada; no se debe inventar una frontera C para llamadas Rust nativas.
7. ASan/UBSan y TSan cuando apliquen; estas herramientas solo cubren caminos ejecutados.
8. Fuzzing de declaraciones/manifiestos y pruebas diferenciales cuando se cambie el parser o el lowering.
9. Pruebas reproducibles de enlace, runtime, compatibilidad y rendimiento.
10. CI completo con la matriz de toolchains/targets declarada. Ningún backend puede marcarse como soportado solo porque compila el código Vega o genera un stub.

## 11. Estado de implementación y criterio de avance

- **C:** implementado mediante ABI C v2. Su representación y límites actuales están en [FFI_C_ABI.md](FFI_C_ABI.md).
- **Manifiesto ABI C:** esquema JSON, parser estricto, fingerprint SHA-256, derivación de interfaz desde AST y comparación con toolchains GCC/Clang reales.
- **Rust:** backend nativo inicial con llamadas directas compiladas por Cargo/rustc; no genera thunks `extern "C"`. El manifiesto SHA-256 registra la interfaz con tipos genéricos completos, `from`, modos, toolchain, target host, lockfile, features, configuración Cargo y variables de compilación. CI verifica escalares y handles opacos, `String` propietario, `read String`/`&str`, retorno prestado `str from`, `mut String`, `own String`, `Result`, `From`, `?`, vida del préstamo y `Drop`.
- **Límites del backend Rust:** solo programas cuyo punto de entrada es `main`, funciones externas síncronas no genéricas y métodos sobre handles opacos; acepta escalares, `String`, `str` bajo las reglas anteriores, `Result` sin vistas anidadas y handles declarados. No admite mezclas C/Rust, layouts externos, funciones async/genéricas, funciones Vega auxiliares, structs/enums/traits Vega, colecciones, closures, retornos prestados sin `from`, retornos prestados dentro de contenedores ni captura de panic a Error Vega. Compila al host actual, perfil dev, recompilando caller y dependencias en el mismo Cargo build. No afirma estabilidad del ABI Rust entre versiones/toolchains ni compatibilidad de bibliotecas precompiladas entre toolchains.
- **C++:** continúa solo como diseño. No existe selector/parser, resolver, puente, backend ni pruebas de integración.

Los siguientes avances deben ampliar las firmas con métodos que retornan vistas `from self`, errores con tipos Vega propios y políticas explícitas de panic, manteniendo las referencias limitadas a la vida inferida por Rust. Los builds mixtos C/Rust requieren una frontera explícita y separada; no se introducirán wrappers C para APIs Rust. C++ seguirá pendiente.

**Regla final:** tres backends no significan tres modelos de memoria. Vega conserva un único modelo de seguridad y cada ABI debe demostrar cómo lo representa. Una capacidad imposible de verificar se rechaza; nunca se relajan las garantías para obtener compatibilidad.
