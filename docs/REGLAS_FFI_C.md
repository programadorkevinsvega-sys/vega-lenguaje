# Reglas normativas de interoperabilidad ABI para Vega

**Estado: normativa de diseño.** Estas reglas son obligatorias para cualquier cambio presente o futuro en `extern`, los ABI C/Rust/C++, sus backends y puentes generados, el runtime, los bindings y las bibliotecas enlazadas. Se conservó el nombre `REGLAS_FFI_C.md` por compatibilidad con los agentes y documentos existentes, pero su alcance es toda la interoperabilidad nativa de Vega. Complementan [la especificación de Vega v0](ESPECIFICACION_V0.md), la [especificación general multi-ABI](FFI_ABI.md) y la [implementación del ABI C](FFI_C_ABI.md). Si una implementación actual contradice estas reglas, la discrepancia debe quedar documentada y la capacidad afectada no puede presentarse como una garantía de seguridad completa.

## 1. Principio rector: cada ABI se adapta a Vega

La interoperabilidad existe para ampliar las capacidades de Vega, no para reducir sus garantías.

1. Ninguna característica FFI puede debilitar las reglas de tipos, ownership, préstamos, movimientos, aliasing, mutabilidad, límites o liberación de memoria de Vega.
2. Ninguna llamada externa puede hacer que el checker acepte una operación que sería inválida en una llamada Vega equivalente.
3. La ausencia de una comprobación implementada no autoriza a asumir seguridad. La opción predeterminada ante un contrato incompleto o una capacidad no soportada es rechazar la compilación.
4. Ninguna limitación accidental del backend, de un lenguaje externo o de una biblioteca cambia la semántica especificada de Vega.
5. Las reglas se aplican de extremo a extremo: parser, resolución de símbolos, tipos, ownership, codegen, ABI, runtime, puente/adaptador y pruebas.

## 1.1 Arquitectura multi-ABI obligatoria

Vega tendrá un único modelo semántico de interoperabilidad y backends separados para C, Rust y C++. No se permite que cada backend defina reglas distintas de tipos, ownership, préstamos o destrucción.

- **ABI C:** ABI explícito y versionado de Vega; la versión implementada actualmente es la 2.
- **ABI Rust nativo:** backend específico para la convención nativa Rust, con compatibilidad ligada al toolchain, al target y al perfil de compilación identificados. No se debe confundir con la ABI C que Rust también puede exportar.
- **ABI C++ nativo:** backend específico para la ABI C++ de la plataforma y toolchain concretos. Debe identificar la familia ABI y las opciones del runtime; no existe una única ABI binaria universal de C++.

Todas las declaraciones deben resolverse a un contrato FFI intermedio común que incluya lenguaje, perfil ABI, firma, tipos, modos de ownership, layout, vida útil, asignador/destructor, errores, toolchain y requisitos de enlace. El parser, el verificador de tipos y el checker de ownership aplican las reglas comunes una sola vez. Cada backend valida además sus propias restricciones y rechaza cualquier combinación que no pueda representar fielmente.

Cuando sea necesario, Vega generará puentes en Rust o C++ y los compilará con sus toolchains. Estos puentes son artefactos administrados por Vega: no deben exigir que el usuario escriba manualmente una fachada C ni permitir conversiones o ownership implícitos. No se debe degradar silenciosamente de Rust/C++ a C ni inferir una ABI por el nombre de un símbolo.

La sintaxis propuesta y el diseño detallado están en [FFI_ABI.md](FFI_ABI.md). Esa especificación es normativa para el diseño, pero no convierte un backend pendiente en una capacidad implementada.

## 2. Todo ABI externo es una frontera de confianza

Las bibliotecas y los runtimes externos permiten operaciones que Vega no puede verificar estáticamente. Una declaración `extern` de C, Rust o C++ es, por tanto, una declaración de confianza: describe lo que el compilador puede comprobar en el lado Vega, pero no demuestra por sí sola que la biblioteca binaria, el runtime anfitrión o el puente cumplan el contrato.

- Cada contrato externo debe corresponder a una biblioteca y una implementación/puente identificados, revisados y documentados.
- La revisión debe comprobar firmas, tipos, orden y layout de campos, modos de ownership, duración de préstamos, errores, callbacks, asignadores, destructores y compatibilidad del ABI/toolchain.
- No se pueden inferir contratos por el nombre de una función, por un `import`, por la firma de otra función ni por convenciones no documentadas.
- No se permite convertir automáticamente una declaración no verificada en una operación confiable.
- Los contratos externos deben considerarse código de frontera privilegiada, aunque la sintaxis actual de Vega no tenga todavía un bloque `unsafe` explícito. No se debe afirmar que el código de una biblioteca o puente externo queda verificado por el checker de Vega.
- ASan, UBSan, TSan, fuzzing y pruebas de integración ayudan a detectar defectos, pero no prueban que una biblioteca C, Rust o C++ arbitraria sea segura.
- Una biblioteca nativa no confiable no debe ejecutarse dentro del mismo proceso esperando que el sistema de tipos la aísle. Para aislarla se necesita otra frontera de proceso, por ejemplo IPC, permisos del sistema operativo y validación del protocolo.

## 3. Contratos de ownership obligatorios

Los modos del lenguaje mantienen exactamente la misma semántica en una llamada externa que en una llamada Vega.

### `read` — préstamo de solo lectura

- La biblioteca puede leer el valor únicamente durante la duración documentada de la llamada.
- No puede modificarlo, liberarlo, transferirlo, guardarlo para uso posterior ni capturarlo en una tarea, hilo o callback que sobreviva a la llamada.
- El ABI no debe exponer a un parámetro prestado indicadores o metadatos que permitan confundirlo con un propietario.
- Una vista prestada debe contener únicamente los datos necesarios para leer, por ejemplo puntero constante y longitud; no debe incluir el indicador de propiedad, capacidad de liberar ni destructor.
- Un calificador `const` en C/C++ o una referencia inmutable en una firma Rust por sí solos no demuestran que el préstamo sea seguro: no impide conservar un puntero, quitar const mediante casts ni usarlo después del retorno.
- Si el ABI no puede representar el préstamo sin exponer la propiedad o sin permitir que escape, el compilador debe rechazar esa combinación hasta que exista una representación segura.

### `mut` — préstamo mutable exclusivo

- Durante toda la llamada debe existir un único acceso mutable compatible con el contrato.
- La biblioteca no puede conservar el puntero, crear alias que sobrevivan al retorno ni acceder concurrentemente al mismo objeto.
- El préstamo no transfiere la propiedad. La biblioteca no puede liberar ni asumir ownership del recurso.
- La representación debe limitar las operaciones a las mutaciones declaradas y preservar las invariantes del valor y su destructor.
- Si una mutación puede reemplazar un recurso o cambiar su representación, el contrato debe definir cómo se transfiere/libera el recurso anterior y cómo queda un único propietario válido en todos los caminos de retorno y error.
- Si no se puede preservar la exclusividad y las invariantes, se rechaza la llamada.

### `own` — transferencia de propiedad

- La propiedad se transfiere una sola vez antes de entrar en la función externa; el lado Vega deja de poder usar o liberar ese valor.
- El contrato especifica quién destruye el valor, con qué función/asignador y bajo qué condiciones.
- El recurso transferido se libera exactamente una vez en todos los caminos, incluidos errores, retornos tempranos y fallos documentados.
- Si la función retorna el recurso, la transferencia de vuelta debe estar definida explícitamente y producir un único dueño válido.
- Nunca se debe mezclar `malloc/free`, asignadores de bibliotecas distintas o destructores incompatibles.
- No se permite asumir que una función consume su argumento si la firma no declara `own`.

### Retornos, handles y registros

- Todo recurso retornado desde una biblioteca externa debe especificar representación, propiedad inicial, validez, asignador y destructor.
- Todo handle opaco propietario debe tener un destructor identificado y un único camino de liberación.
- Los handles opacos no se copian ni clonan implícitamente.
- Los registros que contienen recursos deben definir la propiedad y destrucción de cada campo; recibirlos por valor no convierte automáticamente sus campos en valores triviales.
- No se permite devolver punteros prestados desde una llamada si su origen y vida útil no pueden representarse y verificarse en Vega.
- Ningún camino de error puede dejar recursos sin dueño, con doble dueño o con destructor ambiguo.

## 4. Representación de datos y ABI

1. El artefacto de interfaz generado por cada backend es la fuente de verdad para las firmas y representaciones que el compilador declara compatibles. En C es la cabecera generada; en Rust/C++ son el puente generado y su manifiesto de compatibilidad. Ningún adaptador o puente puede reconstruirlos a partir de suposiciones.
2. No se deben exponer estructuras privadas del runtime ni depender de layouts accidentales del codegen.
3. Los tipos que crucen cualquier ABI deben tener correspondencia explícita en tamaño, signo, alineación, layout, representación, nulabilidad y validez.
4. Todo puntero que cruce la frontera debe tener longitud/capacidad cuando corresponda, alineación válida, duración definida y reglas de acceso explícitas.
5. No se debe tratar una cadena como una cadena C terminada en NUL cuando Vega usa puntero más longitud. Las conversiones a NUL deben validar NUL interno y longitud.
6. Todo texto o buffer recibido desde una biblioteca externa debe validarse o copiarse a una representación Vega válida cuando el contrato no pueda garantizar sus invariantes.
7. En el backend C, un parámetro `read String` requiere una vista ABI no propietaria (actualmente `lg_str_view { const char *ptr; int64_t len; }`) sin campo `heap`. Un `lg_str` propietario no es una representación equivalente para ese préstamo. Los backends Rust y C++ deben definir la vista nativa equivalente sin exponer ownership.
8. La misma regla aplica recursivamente a registros prestados que contengan strings, colecciones, handles u otros recursos: no exponer metadatos de propiedad por el mero hecho de pasar el registro por valor.
9. Un parámetro `mut` de un tipo con recursos necesita una vista mutable no propietaria o un protocolo de reemplazo explícito. No se debe exponer una bandera de ownership mutable sin una prueba de que todos los invariantes y destructores se conservan.
10. Los retornos propietarios y parámetros `own` sí pueden usar una representación propietaria si su asignador y destructor están definidos de forma inequívoca.

**Estado de implementación del backend C:** los parámetros externos `read String` ya usan `lg_str_view { const char *ptr; int64_t len; }`, sin campo `heap`; el caller proyecta estos dos campos desde un `lg_str` local y libera cualquier temporal Vega después del retorno. Los parámetros `read`/`mut` de registros o contenedores con recursos embebidos, así como `mut String`, se rechazan ya en typeck y se vuelven a validar en codegen hasta que exista una vista ABI recursiva no propietaria o un protocolo mutable que preserve el ownership. Los tipos genéricos se comprueban al especializarse. Esto no impide que una biblioteca C deliberadamente hostil retenga un `ptr`: esa conducta viola el contrato externo y exige aislamiento de proceso si no se confía en la biblioteca.

## 5. Rendimiento: sin penalización fuera de la frontera

La seguridad no se obtiene añadiendo trabajo indiscriminado ni se sacrifica para evitarlo.

- El código Vega que no utiliza FFI no debe pagar costes de runtime, memoria, indirección o validación añadidos únicamente por existir soporte multi-ABI.
- Las llamadas FFI admitidas deben ser directas cuando la ABI lo permita; no introducir despacho dinámico, reflexión ni capas de ejecución innecesarias.
- Los préstamos compatibles deben ser de coste mínimo y sin copia. Preferir vistas y transferencias explícitas antes que copias profundas automáticas.
- Las copias, conversiones, validaciones y asignaciones se hacen solo cuando son necesarias para preservar una invariante o adaptar representaciones incompatibles; deben quedar identificadas y justificadas.
- No añadir boxing, heap allocation, refcounting, locks o conversiones de cadenas implícitas en cada llamada sin necesidad demostrada.
- No eliminar comprobaciones, ownership o destructores para mejorar benchmarks.
- Cada cambio que pueda afectar al rendimiento del compilador, runtime o ABI debe incluir una comparación reproducible antes/después en escenarios relevantes. Informar costes de llamadas, copias, asignaciones y tamaño generado cuando sean relevantes.
- No declarar una abstracción «zero-cost» sin evidencia medible. Tampoco prometer coste cero para la transición entre lenguajes: sí se exige que no haya costes ocultos evitables y que el código Vega puro no pague por FFI no utilizado.

## 6. Capacidades que requieren contrato adicional

No habilitar callbacks, funciones retenidas, async/futures, hilos, reentrada o cancelación desde ningún ABI externo hasta definir y probar, como mínimo:

- quién conserva y libera el contexto/callback;
- cuánto dura cada préstamo y qué ocurre al cancelar;
- qué hilo puede ejecutar el callback;
- si hay reentrada al runtime o al mismo objeto;
- cómo se propagan errores, panic y excepciones C++;
- cómo se sincronizan accesos y cómo se garantiza `Send`/compartición;
- cómo se resuelve la destrucción cuando el registro o tarea termina tarde.

Si falta cualquiera de estos contratos, esa capacidad debe rechazarse explícitamente. No simular una capacidad asíncrona como síncrona ni permitir que un préstamo local escape.

## 7. Versionado y compatibilidad

- Los cambios de layout, prototipos, representación de ownership, convención de nombres o reglas de destrucción deben tratarse como cambios del ABI.
- El formato común de manifiesto tiene su propia versión de esquema, independiente de la versión ABI de cada lenguaje. La versión inicial implementada es 1; el ABI C implementado es 2.
- Toda importación nativa debe declarar un manifiesto estricto con lenguaje/perfil ABI, target, host, toolchain, interfaz, ownership, destructores y requisitos de enlace. Los campos desconocidos o ausentes se rechazan.
- El verificador deriva una interfaz esperada directamente del AST Vega (símbolos, firmas, parámetros, modos, retornos, tipos, layouts declarados y destructores) y resuelve el contexto real del compilador C: target, host, identificador, versión, perfil, versión ABI C y opciones relevantes. Una diferencia bloquea la compatibilidad. Solo GCC y Clang están habilitados actualmente.
- El fingerprint SHA-256 detecta cambios en los metadatos tipados. No es una firma digital, no autentica una biblioteca ni demuestra que el binario corresponde al manifiesto.
- Los argumentos de enlace del manifiesto son metadatos y nunca se ejecutan automáticamente durante la validación.
- Todo cambio incompatible debe incrementar la versión del ABI correspondiente o invalidar/recrear el manifiesto y actualizar cabeceras, documentación, fixtures y diagnósticos.
- No cambiar silenciosamente un layout usado por adaptadores ya compilados.
- El compilador debe detectar una versión incompatible cuando sea posible y fallar con un diagnóstico claro, en vez de continuar con comportamiento indefinido.
- Mantener ejemplos de integración ejecutables para cada backend habilitado; una prueba que solo inspecciona texto generado no sustituye compilar y ejecutar el ABI.
- La sintaxis JSON, la derivación AST y los comandos están definidos en [FFI_ABI.md](FFI_ABI.md). `--seal-ffi-manifest` y `--check-ffi-manifest` reciben el programa Vega como argumento posicional y resuelven el toolchain C real desde `CC`/`--cc`; no aceptan target o versiones introducidas manualmente. `VEGA_C_ABI_OPTIONS` declara el perfil de opciones ABI.


## 8. Pruebas y condiciones de aceptación

Todo cambio de interoperabilidad debe incluir, según corresponda:

1. Pruebas positivas y negativas del parser, resolución, tipos y ownership.
2. Pruebas de rechazo para llamadas sin contrato, tipos/modos incompatibles, aliasing mutable y transferencias inválidas.
3. Pruebas de esquema, campos desconocidos/ausentes, fingerprint alterado, ABI no soportado, target/host distintos, toolchain/versiones/perfiles y opciones incompatibles.
4. Prueba de sellado de un borrador JSON y de lectura/validación del manifiesto sellado.
5. Prueba de la CLI `--check-ffi-manifest` con un contexto compatible y al menos un contexto incompatible que deba fallar.
6. Compilación y ejecución de una integración real por cada backend habilitado: adaptador C contra la cabecera generada, puente Rust con el toolchain Rust declarado y puente C++ con el compilador/ABI C++ declarado.
7. Pruebas de destrucción exacta, transferencia `own`, retorno propietario, rutas de error y ausencia de dobles liberaciones.
8. ASan y UBSan para los fixtures nativos ejecutados; TSan cuando se introduzca concurrencia, según disponibilidad y compatibilidad del toolchain.
9. Fuzzing de parser/ABI/manifiesto y pruebas diferenciales cuando se modifiquen esas capas.
10. Pruebas de rendimiento comparables si el cambio afecta al codegen, runtime o representación.
11. CI completo aprobado. No retirar ni rebajar pruebas para conseguir un resultado verde.

Los sanitizadores solo cubren los caminos ejecutados. La revisión del contrato y del puente/adaptador sigue siendo obligatoria.

## 9. Lista de verificación obligatoria para cada PR FFI

Antes de integrar un cambio, el agente debe poder responder afirmativamente:

- [ ] ¿Se preservan todas las reglas de Vega sin excepciones implícitas?
- [ ] ¿Cada llamada externa tiene una firma y modos de ownership verificables?
- [ ] ¿Los préstamos no exponen propiedad ni pueden escapar?
- [ ] ¿Los préstamos mutables son exclusivos y no transfieren ownership?
- [ ] ¿Cada transferencia/retorno tiene un único dueño y destructor compatible?
- [ ] ¿Los punteros, longitudes, layouts, asignadores y errores están definidos?
- [ ] ¿Se rechazan las combinaciones todavía no soportadas?
- [ ] ¿El código Vega sin FFI conserva el mismo coste?
- [ ] ¿Se midieron los costes añadidos en el camino FFI?
- [ ] ¿Hay pruebas negativas y una integración real del backend modificado ejecutada en CI?
- [ ] ¿La versión ABI y todos los documentos están actualizados?

Una respuesta negativa o desconocida bloquea la integración de la capacidad afectada. No se puede sustituir por una advertencia en README ni por la promesa de corregirla después.

## 10. Estado por backend

- **C:** ABI C v2 implementado. Consultar [FFI_C_ABI.md](FFI_C_ABI.md) para representación, símbolos, generación de cabecera, límites y pruebas actuales.
- **Rust nativo:** existe un backend inicial conectado a Cargo/rustc, con manifiesto Rust separado y pruebas de integración ejecutables. Su alcance es limitado: punto de entrada `main`, funciones externas síncronas no genéricas, métodos sobre handles opacos, escalares, `String`, `str` bajo reglas `from`, `Result` sin vistas anidadas y handles declarados. Rechaza programas mixtos C/Rust, funciones genéricas o async, layouts externos, structs/enums/traits Vega, colecciones, closures y captura de panic a errores Vega. La especificación de alcance y pruebas vigentes está en [FFI_ABI.md](FFI_ABI.md), secciones 6 y 11. No afirmar soporte fuera de ese subconjunto.
- **C++:** reglas y arquitectura especificadas en [FFI_ABI.md](FFI_ABI.md), pero el selector, puente, backend nativo y pruebas de integración aún no están implementados. No declarar esta capacidad como soportada.

La suite C no sustituye las pruebas específicas de Rust o C++. Cada backend nuevo debe aportar integración ejecutable en su toolchain y CI antes de anunciarse como soportado.

## 11. Regla final

**Vega nunca debilita su seguridad ni su rendimiento para aceptar una biblioteca nativa.** Si una integración no puede respetar los contratos de Vega, se rediseña mediante una vista o puente generado con garantías explícitas, se aísla en otro proceso o no se admite.