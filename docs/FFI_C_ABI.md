# ABI FFI de Vega v0 para C

Este documento define la frontera síncrona entre Vega y un adaptador C nativo. El ABI es explícito y versionado; no depende de convenciones privadas del backend.

Las reglas de seguridad y rendimiento obligatorias están en [REGLAS_FFI_C.md](REGLAS_FFI_C.md). Este documento describe la ABI que está implementada; no convierte por sí mismo una declaración `extern` en una prueba de que una biblioteca C respete el contrato.

## Estado y limitaciones de seguridad

- El checker valida tipos, modos y movimientos del lado Vega. No puede verificar el comportamiento interno de un binario C.
- El prototipo C `const` no impide conservar un puntero ni demuestra que una biblioteca no lo libere o lo use después del retorno.
- La representación actual de `lg_str` incluye `heap`, incluso cuando se usa en un parámetro `read`. Por ello, el ABI actual no separa todavía físicamente una vista prestada de un descriptor propietario para `read String`.
- La regla de diseño exige una vista no propietaria, como `lg_str_view { const char *ptr; int64_t len; }`, sin bandera de propiedad. Hasta que esa representación esté implementada y probada, no se debe afirmar que el caso `read String` satisface esa regla frente a adaptadores no conformes.
- La misma precaución aplica a registros por valor que contengan recursivamente strings u otros recursos propietarios.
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
| `String` / `str` | `lg_str` |
| `Error` | `lg_Error` |
| Registro externo con campos | `struct lg_<módulo>_<tipo>` por valor |
| Tipo externo opaco | wrapper `struct lg_<módulo>_<tipo> { void *ptr; }` |
| `Option[T]`, `Result[T,E]`, `List[T]`, `Map[K,V]` | structs con layout emitido en la cabecera generada |

Los campos de registros externos conservan el orden declarado y se nombran `f_<campo>` en C. Un registro externo no se construye desde Vega; la librería C puede devolverlo o recibirlo bajo el modo declarado. El código generado libera recursivamente los campos que contienen memoria propia.

Un tipo declarado como `type Buffer` sin campos es opaco. La biblioteca lo representa con un `void *`; Vega no interpreta ni desreferencia ese puntero. La biblioteca debe exportar un destructor con firma `void vega_<módulo>_<tipo>_drop(void *)`. Vega genera un wrapper que llama al destructor solo si `ptr != NULL`, y luego pone el puntero a `NULL`. Esto permite una ruta de destrucción única incluso si el helper recibe por error el mismo wrapper dos veces.

Para transferir memoria de cadenas desde C a Vega, el adaptador devuelve un `lg_str` con `heap = 1` y un buffer compatible con `free`; Vega lo libera mediante `lg_drop_str`. Para un parámetro `own String` recibido por C, el adaptador se hace cargo del buffer y puede liberarlo con `lg_drop_str(&valor)` si incluye la cabecera ABI generada, o con `vega_drop_string(&valor)` desde `include/vega_ffi.h`. Para `heap = 0`, el contenido es una vista y nunca se libera.

## Modos y ownership

Los modos del contrato frontend se convierten directamente a la firma C:

| Vega | C | Efecto |
|---|---|---|
| lectura (sin marcador) | valor por valor, calificado `const` en el prototipo | préstamo; no guardar ni liberar el valor o sus recursos |
| `mut` | puntero al valor | préstamo mutable exclusivo durante la llamada; puede modificar el valor, pero la propiedad permanece en Vega y el valor debe seguir siendo válido al retornar |
| `own` | valor por valor | transfiere la propiedad a la función C |

El receptor `self` sigue exactamente la misma regla. En modo `own`, Vega apaga su indicador de dueño antes de ejecutar la llamada. La biblioteca debe conservar o liberar el recurso recibido exactamente una vez. En modo `read` y `mut`, la biblioteca no puede retener el préstamo después de retornar; cualquier sustitución interna debe dejar una representación válida con exactamente un propietario. El backend nunca clona un handle opaco; cualquier intento de duplicarlo es rechazado o cae en un panic defensivo del runtime.

Cuando C devuelve un handle opaco, la propiedad pasa a Vega y el destructor del módulo será llamado al terminar el alcance, al reemplazar el valor o al transferirlo a otro dueño. Para registros por valor, el backend genera destructores de campos usando sus tipos declarados.

## Alcance actual y frontera de confianza

- Se implementan llamadas C síncronas, métodos con receptores tipados, tipos opacos, registros externos por valor, generación de cabecera, transferencia `own` y liberación determinista.
- Las funciones externas `async`, `await`/futures C, métodos externos genéricos y callbacks C con valores función aún no están soportados por el backend. El frontend puede analizar contratos `async`, pero codegen los rechaza explícitamente; esto no simula asincronía como una llamada síncrona.
- No hay descubrimiento automático de bibliotecas dinámicas: el proyecto debe proporcionar fuentes, objetos o bibliotecas mediante `--link-arg`.
- Un contrato `extern` sigue siendo una frontera de confianza. El compilador comprueba al llamador, pero no puede inspeccionar una biblioteca binaria ni obligarla a respetar préstamos, ownership, layout o validez de punteros. El adaptador debe implementar exactamente esta ABI.

La suite `tests/seguridad/ffi` compila y ejecuta un adaptador real bajo ASan/UBSan; verifica lectura, préstamo mutable, transferencia `own`, destructor de handle y liberación de una cadena de un registro externo.
