# ABI FFI de Vega v0 para C

Este documento define la frontera síncrona entre Vega y un adaptador C nativo. El ABI es explícito y versionado; no depende de convenciones privadas del backend.

La arquitectura común y los requisitos normativos para C, Rust y C++ están en [FFI_ABI.md](FFI_ABI.md); las reglas obligatorias están en [REGLAS_FFI_C.md](REGLAS_FFI_C.md). Este documento describe exclusivamente la ABI C que está implementada. No especifica ni implica soporte nativo Rust/C++, y una declaración `extern` no demuestra por sí misma que una biblioteca C respete el contrato.

## Estado y limitaciones de seguridad

- El checker valida tipos, modos y movimientos del lado Vega. No puede verificar el comportamiento interno de un binario C.
- El prototipo C `const` no impide conservar un puntero ni demuestra que una biblioteca no lo libere o lo use después del retorno.
- Los parámetros externos `read String` se representan como `lg_str_view { const char *ptr; int64_t len; }`, sin bandera `heap`, y la llamada generada proyecta el descriptor propietario local a esa vista.
- Los parámetros `read` o `mut` de registros/contenedores que contienen recursos se rechazan en typeck y codegen hasta implementar vistas ABI recursivas. También se rechaza `mut String`, porque un puntero a `lg_str` expondría el estado de propiedad. Los parámetros genéricos se validan de nuevo al especializar el tipo concreto en codegen.
- ASan/UBSan detectan defectos en los caminos ejecutados; no sustituyen la revisión del adaptador ni garantizan que una biblioteca arbitraria cumpla el contrato.
- Una biblioteca C no confiable debe aislarse fuera del proceso Vega. El ABI in-process no es una sandbox.


## Generar la cabecera y enlazar el adaptador

Para el mismo archivo Vega que se va a compilar:

```sh
vega --emit-ffi-header ejemplos/programa.lang > programa_ffi.h
vega --build -o programa \
  --link-arg adaptador.c \
  --link-arg -L/ruta/a/lib \
  --link-arg -lnativa \
  ejemplos/programa.lang
```

Los argumentos `--link-arg` se pasan a `cc` después del C generado y pueden repetirse. También pueden ser archivos fuente C, objetos, flags del linker o bibliotecas. La cabecera generada debe corresponder a la misma fuente/instanciaciones Vega que se compilan. El adaptador la incluye con `#include "programa_ffi.h"`; así recibe los layouts y prototipos exactos que produjo el compilador.

`include/vega_ffi.h` contiene los tipos base y macros para adaptadores pequeños que no necesitan un layout generado. No debe incluirse junto con una cabecera ABI generada en la misma unidad de traducción porque esta última ya incluye el runtime y los tipos base.

## Manifiesto de compatibilidad

El esquema común está en [FFI_ABI.md](FFI_ABI.md). Para C se declara el perfil `vega-c` y la versión 2. El fixture mínimo está en [tests/fixtures/ffi-manifest-c-v2.json](../tests/fixtures/ffi-manifest-c-v2.json) y la declaración Vega de prueba en [tests/fixtures/ffi-manifest-mathkit.lang](../tests/fixtures/ffi-manifest-mathkit.lang).

El manifiesto se construye desde un borrador de identidad de biblioteca y el AST del programa Vega:

```sh
vega --seal-ffi-manifest mathkit.draft.json programa.lang > mathkit.ffi.json
vega --check-ffi-manifest mathkit.ffi.json programa.lang
```

Ambos comandos resuelven el compilador C real mediante `CC` o `--cc` (por defecto `cc`), consultan GCC/Clang para obtener versión y target, y derivan el host de ejecución. Las firmas, modos, retornos, tipos, layouts declarados y destructores se extraen directamente del bloque `extern` asociado a `library.module` (o `library.name` si no se especifica). No se necesita un JSON separado con la interfaz esperada.

El build C también usa el mismo resolver. `VEGA_C_ABI_OPTIONS` declara opciones adicionales que afectan a la representación ABI; se incluyen en el fingerprint de compatibilidad y se aplican al C generado. Solo GCC y Clang están habilitados en esta fase.

Límites explícitos: no se valida todavía el hash o contenido del artefacto de biblioteca; el fingerprint protege los metadatos, no autentica el binario ni al proveedor. La CLI de manifiestos rechaza declaraciones externas genéricas hasta resolver sus especializaciones concretas. Los campos `link` siguen siendo metadatos y no se ejecutan automáticamente durante la validación.

## Nombres de símbolos

Se usa enlace C con nombres deterministas:

| Declaración Vega | Símbolo C |
|---|---|
| `fn open(...)` en `extern store:` | `vega_store_open` |
| `fn read(self: store.Buffer)` | `vega_store_Buffer_read` |
| Destructor de `type Buffer` opaco | `vega_store_Buffer_drop` |

Un método recibe el receptor como primer argumento C. En nombres de módulo o tipo, cada carácter que no sea ASCII alfanumérico o guion bajo se normaliza a guion bajo. Los nombres se prefijan siempre con `vega_` para evitar colisiones con símbolos del sistema.

Para funciones externas genéricas libres, el backend monomorfiza cada uso y añade `__` más los nombres de tipos concretos, por ejemplo `vega_http_json__User`. Los métodos externos genéricos aún no están soportados.

## Representación de tipos

| Tipo Vega | ABI C |
|---|---|
| `Int` | `int64_t` |
| `Float` | `double` |
| `Bool` | `bool` |
| `Unit` | `lg_unit` (retornar cero) |
| `String` propietario (retorno / `own`) | `lg_str` |\n| `String` en parámetro `read` externo | `lg_str_view` (solo `ptr` + `len`) |\n| `str` usado como vista externa `read` | `lg_str_view` |
| `Error` | `lg_Error` |
| Registro externo con campos | `struct lg_<módulo>_<tipo>` por valor |
| Tipo externo opaco | wrapper `struct lg_<módulo>_<tipo> { void *ptr; }` |
| `Option[T]`, `Result[T,E]`, `List[T]`, `Map[K,V]` | structs con layout emitido en la cabecera generada |

Los campos de registros externos conservan el orden declarado y se nombran `f_<campo>` en C. Un registro externo no se construye desde Vega; la librería C puede devolverlo o recibirlo bajo el modo declarado. El código generado libera recursivamente los campos que contienen memoria propia.

Un tipo declarado como `type Buffer` sin campos es opaco. La biblioteca lo representa con un `void *`; Vega no interpreta ni desreferencia ese puntero. La biblioteca debe exportar un destructor con firma `void vega_<módulo>_<tipo>_drop(void *)`. Vega genera un wrapper que llama al destructor solo si `ptr != NULL`, y luego pone el puntero a `NULL`. Esto permite una ruta de destrucción única incluso si el helper recibe por error el mismo wrapper dos veces.

Para transferir una cadena propietaria desde C a Vega, el adaptador devuelve un `lg_str` con `heap = 1` y un buffer compatible con `free`; Vega lo libera mediante `lg_drop_str`. Para un parámetro `own String` recibido por C, el adaptador se hace cargo del buffer y puede liberarlo con `lg_drop_str(&valor)` si incluye la cabecera ABI generada, o con `vega_drop_string(&valor)` desde `include/vega_ffi.h`. Un parámetro externo `read String` no recibe `lg_str`: recibe `lg_str_view`, que contiene solo `const char *ptr` e `int64_t len` y nunca se libera. El descriptor `lg_str` se materializa temporalmente en el llamador; si la expresión era temporal, Vega la libera después del retorno C.

## Modos y ownership

Los modos del contrato frontend se convierten directamente a la firma C:

| Vega | C | Efecto |
|---|---|---|
| lectura (sin marcador) | escalar/handle: valor `const`; `String`: `lg_str_view` | préstamo; no guardar ni liberar ni retener el puntero |
| `mut` | puntero al valor solo para tipos sin recursos embebidos y handles opacos | préstamo mutable exclusivo durante la llamada; propiedad permanece en Vega |
| `own` | valor por valor | transfiere la propiedad a la función C |

El receptor `self` sigue exactamente la misma regla. En modo `own`, Vega apaga su indicador de dueño antes de ejecutar la llamada. La biblioteca debe conservar o liberar el recurso recibido exactamente una vez. En modo `read` y `mut`, la biblioteca no puede retener el préstamo después de retornar. `mut String` y parámetros `read`/`mut` de registros con recursos embebidos se rechazan hasta disponer de vistas recursivas seguras. El backend nunca clona un handle opaco; cualquier intento de duplicarlo se rechaza.

Cuando C devuelve un handle opaco, la propiedad pasa a Vega y el destructor del módulo será llamado al terminar el alcance, al reemplazar el valor o al transferirlo a otro dueño. Para registros por valor, el backend genera destructores de campos usando sus tipos declarados.

## Alcance actual y frontera de confianza

- Se implementan llamadas C síncronas, métodos con receptores tipados, tipos opacos, registros externos por valor, generación de cabecera, transferencia `own` y liberación determinista.
- Las funciones externas `async`, `await`/futures C, métodos externos genéricos y callbacks C con valores función aún no están soportados por el backend. El frontend puede analizar contratos `async`, pero codegen los rechaza explícitamente; esto no simula asincronía como una llamada síncrona.
- No hay descubrimiento automático de bibliotecas dinámicas: el proyecto debe proporcionar fuentes, objetos o bibliotecas mediante `--link-arg`.
- Un contrato `extern` sigue siendo una frontera de confianza. El compilador comprueba al llamador, pero no puede inspeccionar una biblioteca binaria ni obligarla a respetar préstamos, ownership, layout o validez de punteros. El adaptador debe implementar exactamente esta ABI.

La suite `tests/seguridad/ffi` compila y ejecuta un adaptador real bajo ASan/UBSan; verifica lectura de handles, `read String` mediante `lg_str_view` (literal y variable), préstamo mutable de handle, transferencia `own`, destructor de handle y liberación de una cadena de un registro retornado. Pruebas negativas del backend verifican el rechazo de registros prestados con recursos y `mut String`.

La ABI es la versión **2**: introduce `lg_str_view` para parámetros externos `read String`. Los adaptadores deben compilarse contra la cabecera generada correspondiente a esta versión.
