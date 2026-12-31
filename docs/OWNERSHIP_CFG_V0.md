# CFG de ownership del frontend Vega — v0

La ruta comprometida para demostrar matemáticamente las reglas de este CFG está en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md) y [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). El objetivo semántico correspondiente es [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md); la formalización se hará sobre el CFG existente y no lo sustituye.

## Estado

El frontend genera un CFG explícito por función en `FrontendFunction.ownership_cfg`, implementado en `src/ownership_cfg.rs`. Cada bloque contiene una única secuencia ordenada de `OwnershipInstruction::Event` y `OwnershipInstruction::Operation`, seguida de un terminador de control. El lowering lo construye después de typeck y del checker AST; `verified_ir::verify` vuelve a construir el CFG esperado desde el frontend estructurado, compara ambas representaciones y ejecuta el análisis de flujo.

Los modelos fundamentales se exponen también por `ownership_cfg::model`, sin exponer el `Builder`. El estado de lugares tiene un módulo de tipos independiente; la unión de estados depende de ese tipo, no al revés.

ASM consume directamente este CFG frontend verificado para su ruta escalar `Copy`; sus rutas nativas de `String` y `Map` consumen Resource SSA verificada. C consume la `ResourceSsaModule` canónica para `String`, `List[Int]` y especializaciones recursivas concretas de `Map`, sin fallback AST. Rust conserva su ruta Cargo/rustc independiente. El CFG frontend no es todavía el modelo low-level SSA de `ScalarLowLevelModule.functions`, que aún no recibe lowering de programas fuente, ni significa que todos los backends ya compartan una única representación de codegen.

## Grafo de control

Cada bloque contiene instrucciones semánticas ordenadas y un terminador. Los destinos son IDs densos y se comprueban antes del análisis.

Las operaciones ejecutables son `Declare(local, value)`, `AssignLocal(local, value)`, `AssignPlace(target, value)` y `Evaluate(value)`. El retorno se transporta en el terminador `Return`; las ramas y bucles se representan mediante terminadores y aristas, no como llamadas ocultas al AST.

`OwnershipInstruction` conserva en una sola secuencia el orden relativo de lecturas, préstamos, movimientos, finalización de préstamos, solicitudes de Drop y operaciones ejecutables. El verificador procesa los eventos en esa misma secuencia; los backends recorren las operaciones sin reordenarlas respecto de los eventos. Los métodos `events()` y `operations()` son vistas de lectura para análisis y pruebas, no almacenamiento separado. En esta ruta del CFG frontend, ASM acepta únicamente el subconjunto escalar `Copy` y rechaza eventos propietarios que no tengan lowering en esa ruta. Esto no contradice los emisores nativos separados de `String` y `Map`, que consumen Resource SSA. Esta secuencia es la IR del CFG frontend; no equivale todavía a la IR low-level SSA de `ScalarLowLevelModule.functions`.

| Construcción Vega | CFG |
|---|---|
| `if / else` y cadenas `else if` | `Branch` y bloque de unión |
| `while` | bloque de condición, bifurcación, cuerpo y arista de retorno |
| `for` | `ForNext`, cuerpo, arista de retorno y salida |
| `match` | terminador `Match` con una arista por patrón |
| `break` | salto al bloque de salida del bucle |
| `continue` | salto al bloque de condición/siguiente iteración |
| `return` | terminador `Return` tras cerrar préstamos de iteradores y emitir limpieza |

Los bloques creados para ramas sin continuación no se confunden con una caída implícita al bloque siguiente. La verificación no inventa destinos ni caminos.

## Eventos de ownership

Los eventos de la IR representan los cambios de estado que el análisis debe validar:

- `Init(place)`: inicializa un binding o una proyección. Los parámetros llegan inicializados en el estado de entrada y no reciben un `Init` redundante. Inicializar de nuevo un local propietario todavía vivo se rechaza hasta que exista un `Drop` o una transferencia explícita; reinicializar un campo exige que el agregado siga inicializado.
- `Read(place)`: lee un lugar completamente disponible y respeta préstamos mutables activos.
- `Move(place)`: transfiere el valor y marca el lugar como movido. Mover desde parámetros `read/mut`, vistas o referencias se rechaza.
- `BorrowShared(loan, origin, holder)`: inicia un préstamo compartido.
- `BorrowMut(loan, origin, holder)`: inicia un préstamo mutable exclusivo.
- `EndBorrow(loan)`: finaliza exactamente el préstamo activo identificado por ese ID.
- `EndBorrowIfActive(loan)`: limpieza idempotente del titular al abandonar un ámbito; si el préstamo sigue activo, lo finaliza; si ya expiró por último uso o no nació en esa rama, no modifica el estado. `EndBorrow` sigue siendo estricto.
- `Drop(place, type)`: solicitud tipada de destrucción, condicional al estado inicializado del lugar.
- `AssumeVariant(place, variant)`: registra el discriminante demostrado por la arista del patrón antes de acceder a sus payloads.

Cada generación de un préstamo persistente lleva un `LoanId` propio, un origen estructural y el local titular. Las vistas mutables producen `BorrowMut`; no se degradan a préstamos compartidos. La reasignación finaliza condicionalmente el préstamo anterior y crea una nueva generación. En una unión se combinan los orígenes si llega el mismo ID en ambos caminos. También se pueden fusionar IDs distintos cuando hay exactamente un préstamo por lado con el mismo titular y modo; se conservan todos los IDs como alias de finalización. Si el préstamo falta en un camino, el modo cambia o el emparejamiento es ambiguo, el verificador rechaza la unión conservadoramente.

## Temporales propietarios

Cada expresión propietaria que no sea un lugar estable (`Local`, `Field` o `Index`) recibe un slot temporal oculto con una relación explícita `ValueId -> LocalId`. El verificador comprueba que el tipo del slot coincide con el tipo propietario de la expresión, que los IDs no se duplican y que ninguna expresión propietaria no-place se queda sin slot.

El CFG inicializa el slot y conserva el valor hasta el punto de consumo. Una declaración, asignación o retorno registra `Move` desde el temporal y luego inicializa el destino o transfiere el resultado. Los temporales intermedios se destruyen al finalizar la expresión; los usados como iterable de `for` o scrutinee de `match` sobreviven hasta la salida del constructo. Una solicitud `Drop` posterior a un movimiento es condicional y no vuelve a destruir el valor movido.

## Propagación con `?`

Una expresión `?` cuyo operando tiene tipo `Option` o `Result` se representa mediante un terminador `Try` con dos destinos: éxito y error. El éxito continúa la evaluación normal. El error termina en `Propagate`, después de finalizar préstamos temporales, destruir temporales aún inicializados y ejecutar la limpieza de los ámbitos activos. El verificador comprueba que el operando existe y conserva uno de esos tipos. Si la propagación ocurre dentro de uno o varios bucles, el camino de error finaliza primero los préstamos activos de sus iteradores (del bucle interior al exterior) antes de destruir temporales o iterables. La ruta normal conserva esos préstamos hasta el bloque de salida de cada bucle.

Los préstamos persistentes de vistas titularizadas que abandonan ámbitos se finalizan antes de emitir los `Drop` de sus orígenes. El análisis de último uso también inserta `EndBorrow` en las aristas que salen hacia terminadores terminales o caminos donde el titular deja de estar vivo.

## Préstamos y último uso

El lowering crea préstamos temporales para accesos de llamada y préstamos persistentes para vistas cuyo origen puede demostrarse. El análisis de liveness calcula los usos vivos sobre el CFG hasta estabilizarse. Inserta `EndBorrow`:

1. después del último uso del titular, mediante `EndBorrowIfActive` para tolerar IDs alternativos o caminos donde el préstamo no nació;
2. antes de que el titular sea reinicializado;
3. en la arista que deja de necesitar el titular cuando solo un camino termina su vida.

Los bucles participan en el mismo análisis de liveness de punto fijo. El préstamo del iterable de un `for` permanece activo a través del cuerpo y de las aristas `continue`; se finaliza al tomar la salida o al retornar desde dentro del bucle.

No se inventa un origen para una vista. Si el origen de una vista no puede resolverse a un lugar local o a un contrato de retorno `from` conocido, el lowering falla de forma conservadora.

## Estado por campo y enum

`PlacePath` está compuesto por un `LocalId` raíz y una secuencia de proyecciones:

- `Field(name)`: campo de un agregado.
- `VariantField(variant, index)`: payload de una variante demostrada.
- `DynamicIndex`: índice dinámico, que se trata conservadoramente como alias solapado.

Dos campos estructurales distintos son disjuntos; dos índices dinámicos pueden solaparse. Los payloads se acceden solo después de registrar la variante activa en el bloque correspondiente.

Los estados se mantienen por proyección, no solo por variable. Mover un campo no mueve automáticamente a sus hermanos; leer el agregado completo queda prohibido mientras haya partes movidas o no inicializadas. Reinicializar una proyección restablece sus descendientes. Una unión de caminos combina los estados de cada proyección y conserva `Maybe` cuando las ramas no coinciden.

## Uniones y bucles

El verificador usa una worklist de bloques y vuelve a procesar destinos cuando cambia el estado entrante. El dominio contiene estados de inicialización/movimiento por lugar, préstamos activos y variantes conocidas. Las uniones de estados se repiten hasta alcanzar el punto fijo; existe un límite defensivo de iteraciones para detectar errores de convergencia. Las uniones de préstamos persistentes conservan todos los orígenes demostrables y los IDs de cada rama; no se interpretan como equivalentes los préstamos temporales sin titular.

Un recurso que llega a una salida como inicializado o posiblemente inicializado sin una solicitud de Drop/transferencia se rechaza. Los préstamos que siguen activos en `Return` o `Unreachable` también se rechazan. Las uniones no pueden ocultar un préstamo presente solo en una rama si el titular todavía necesita ese préstamo.

## Layouts verificados y Drop glue recursivo

`FrontendModule.layouts` conserva los layouts fuente de structs, enums y tipos externos. `drop_glue::verify_type_layouts` comprueba nombres y campos duplicados, argumentos genéricos, tipos no declarados, campos que intentan almacenar vistas, reglas de `Copy` y recursión por valor sin indirección. Los tipos genéricos se conservan como plantillas: no se inventa un tamaño para un parámetro no especializado.

El perfil físico inicial es x86-64 Linux/System V (`TargetDataLayout::x86_64_sysv`). El cálculo produce tamaño, alineación, padding, offsets de campos, discriminante y offset de payload para structs, enums, `Option`, `Result`, `String`, `List`, `Map` y handles C opacos. Los layouts no genéricos se materializan durante la verificación. Un tipo que contenga un opaco `extern "Rust"` conserva su contrato de destructor nativo, pero no recibe un tamaño C ficticio: ese layout lo determina `rustc`.

El tipo builtin `Request` de `import net` también se conserva como layout verificado: sus campos `method`, `path`, `body` y `headers` son cuatro `String` propietarios. El cálculo x86-64 produce 96 bytes con alineación 8, y su Drop glue recursivo libera las cuatro cadenas. `Listener` y `Conn` se tratan como handles builtin del runtime, no como structs con campos Vega.

`DropGluePlan` construye un grafo de glue recursivo por tipo concreto. Conserva orden de campos, selecciona solo la variante activa, destruye solo el payload activo de `Option/Result`, recorre elementos de contenedores y delega recursos opacos a sus contratos C o Rust nativo. `verified_ir::verify` exige que cada evento `Drop` tenga un plan recursivo verificable y, cuando corresponde, un layout físico conocido.

`Future[T]` es una excepción explícita, no un tipo cuyo layout se adivina: el typeck lo produce para funciones `async`, pero todavía no existe el lowering de state machine/cancelación. El CFG conserva un plan `DeferredAsyncFuture` no ejecutable; no se calcula su tamaño, el ejecutor devuelve error y el probe C lo rechaza. La deuda solo se permite dentro de funciones `async`, que los backends actuales ya rechazan. Cuando exista async lowering, deberá materializar los campos de la state machine y su destructor real antes de eliminar este diferimiento.

El ejecutor instrumentable `execute_drop_glue` permite contar llamadas de destructor y comprobar orden y campos movidos. `execute_verified_drop_path` añade una capa de pruebas sobre el CFG real verificado: recorre una ruta de bloques suministrada, valida cada arista contra su terminador y ejecuta los eventos `Move`/`Drop` en su orden relativo a las operaciones. El ejecutor resuelve el destino de un movimiento a partir de la operación de binding/asignación, del `Init(place)` de los bindings de patrones o del terminador `Return`. Las llamadas con parámetros `own` y receptores `own self` conservan el destino como transferencia de llamada; el retorno de una expresión de llamada también distingue los argumentos consumidos del resultado devuelto. Un movimiento local queda pendiente hasta el `Init` del nuevo titular y se instala en ese slot; la prueba debe proporcionar el almacenamiento instrumentado de destino, que no puede contener otro propietario vivo. Un movimiento sin valor vivo o una transferencia local que no alcanza su `Init` se rechaza. Los `Drop` condicionales solo destruyen los valores todavía presentes, y el resultado conserva un registro de las transferencias instaladas más las transferencias que salen hacia un caller/callee. Las regresiones cuentan las destrucciones recursivas en ambas ramas de una unión, movimientos parciales hasta el nuevo binding, retorno, propagación `?`, aristas de bucles anidados y salida `Unreachable`. `Unreachable` es un terminador CFG explícito, no un modelo de panic/unwind; esos mecanismos siguen pendientes porque aún no tienen representación de limpieza en el CFG. Este ejecutor es un arnés de conformidad y no un backend ni un intérprete de programas Vega completo.

Además, `emit_c_drop_glue_probe` emite un subconjunto de C desde el plan verificado; una prueba lo compila y ejecuta con contadores reales para destructores C opacos y cadenas. Este emisor es **un arnés de conformidad**, no está conectado al backend C de producción. El probe compara con `_Static_assert` tamaños y offsets C contra el cálculo de Vega, y comprueba variantes activas, campos movidos y llamadas repetidas.

Siguen pendientes antes de ampliar el soporte propietario más allá de los subconjuntos ya implementados:

- completar la conexión de layouts y Drop glue para nuevos agregados y recursos, sin afirmar que C y ASM consuman ya una única IR low-level común;
- completar la liberación e identidad de elementos dinámicos para contenedores genéricos y recursos FFI; String y las especializaciones concretas de Map ya tienen rutas de runtime documentadas;
- resolver las instancias genéricas concretas y sus planes en la etapa de monomorfización;
- ampliar la cobertura de rutas hasta cubrir sistemáticamente todas las salidas y combinaciones de ramas/bucles; ya hay ejecuciones seleccionadas para movimiento parcial hacia un nuevo binding, retorno, propagación `?`, bucles anidados con aristas de continue/break y `Unreachable`. Panic/unwind y cancelación async siguen pendientes porque el CFG no los representa todavía.

El backend ASM consume este CFG frontend para el subconjunto escalar Copy; sus rutas nativas de String y Map consumen Resource SSA. C consume Resource SSA para String, List[Int] y las especializaciones concretas de Map. Ningún backend admite todavía codegen general de Struct/Enum ni debe aceptar recursos o combinaciones fuera de los subconjuntos documentados.

## Límites deliberados

- El checker AST sigue siendo obligatorio y aporta la comprobación semántica previa. El CFG no lo reemplaza.
- Las referencias persistentes solo se representan si su origen está demostrado. Las declaraciones externas con cláusula `from` explícita se transportan como contratos de procedencia y se validan contra sus parámetros; si no existe una cláusula `from` válida, el lowering rechaza la vista.
- Los índices dinámicos se solapan conservadoramente.
- La extracción de payloads se modela mediante proyecciones de variante. Los layouts v0 y los planes recursivos ya se verifican, pero no habilitan por sí solos generación de código de producción.
- El CFG frontend no introduce todavía phi-values ni sustituye la IR low-level SSA; `ScalarLowLevelModule.functions` sigue sin lowering desde programas fuente.
- ASM consume este CFG únicamente para el subconjunto escalar Copy y rechaza explícitamente operaciones no soportadas. C y Rust todavía no lo consumen como representación de codegen.

### Seguimiento de préstamos persistentes (endurecimiento)

Cada generación de una vista persistente recibe un `LoanId` nuevo. Las vistas `Ref[Mutable, T]` y las vistas Vega cuyo acceso comprobado es mutable generan `BorrowMut`; no se degradan a `BorrowShared`. Al reasignar el titular se finaliza condicionalmente el préstamo anterior y se reemplaza su procedencia.

El análisis de último uso vuelve a localizar el evento de creación por `LoanId` y titular, porque la inserción de `EndBorrow` puede desplazar índices. Las visitas del recorrido de liveness distinguen la posición inicial del bloque de una entrada por backedge. La propagación con `?` cierra los préstamos de iteradores de todos los bucles envolventes, del interior hacia el exterior, antes de destruir temporales o iterables.


### Ejecutor multi-función y continuidad de identidad del propietario

El CFG incorpora OwnershipOperation::Invoke { call } en la misma secuencia ordenada de eventos. Se emite después de evaluar receptor/argumentos y de los eventos Move/préstamo correspondientes, y antes de materializar el temporal del resultado. Así, la llamada es un punto de ejecución explícito y no una asociación reconstruida únicamente por proximidad entre instrucciones.

multi_function_drop::execute_verified_drop_program_path es el coordinador inter-función del harness. Mantiene slots e identidades de propietarios separados por frame, valida el CFG de cada función antes de ejecutarlo y resuelve llamadas directas o métodos a cuerpos Vega presentes en el módulo. Una transferencia own extrae el valor del caller y lo instala en el parámetro del callee sin clonarlo. Un retorno propietario sale del frame del callee, se instala automáticamente en el temporal de la expresión de llamada y continúa por las operaciones del caller. Los destructores se ejecutan en el frame que posee el valor cuando alcanza su evento Drop.

El harness asigna un DropOwnerId separado de LocalId y ValueId. El ID raíz y las identidades relativas de campos estructurales/payloads de enum se mueven junto con el valor. DropCallTrace registra por separado los IDs raíz y los IDs descendientes de receptor, argumentos y resultado, para verificar que ni el paso al callee ni el retorno crean una identidad nueva. Las identidades activas, en tránsito, destruidas y escapadas se auditan al final de la ejecución; el Drop repetido de cualquier ID se rechaza.

Las regresiones de multi_function_drop.rs cubren: una llamada posicional own destruida en el callee; un método que consume own self; un retorno que conserva el ID raíz; una cadena entry → relay → identity con dos llamadas y dos retornos; y un agregado Pair con dos campos Token que se transfiere, vuelve como retorno y se destruye en el caller. La prueba del agregado comprueba que los IDs de left y right registrados antes de la llamada coinciden con los IDs registrados en el retorno y con los que se destruyen exactamente una vez. También se rechazan funciones genéricas sin especialización y llamadas que no tienen un cuerpo Vega verificable.

Este coordinador sigue siendo un harness de conformidad, no un intérprete ni runtime de producción. Cada función invocada necesita una ruta CFG previamente seleccionada; no se calculan condiciones de if, match o bucles. Solo se ejecutan funciones Vega con cuerpo y llamadas directas/métodos que puedan resolverse sin ambigüedad. Las llamadas indirectas y externas sin cuerpo ejecutable se rechazan. Los préstamos de recursos read/mut entre frames aún no tienen representación instrumentada y se rechazan; las firmas de parámetros propietarios own sí se transfieren. Las funciones genéricas sin monomorfizar y las funciones async se rechazan. Un Unreachable en un callee no reanuda el caller porque todavía no existe limpieza de panic/unwind de toda la pila. La ruta Try/Propagate tampoco sustituye todavía una semántica ejecutable completa de Result/Option ni el análisis de cancelación. Las identidades descendientes se limitan a proyecciones estructurales conocidas: los elementos dinámicos internos de List/Map no tienen todavía IDs individuales por índice/clave en este harness.

Por tanto, este avance automatiza la coordinación own, own self y retornos para los casos soportados, y comprueba la continuidad de identidad de agregados estructurales entre frames. No cierra todavía la integración con asignadores/runtime reales de List/Map/FFI, monomorfización de funciones genéricas, panic/unwind/cancelación, perfiles físicos adicionales ni la conexión del Drop glue a la IR común y a los backends de producción.
