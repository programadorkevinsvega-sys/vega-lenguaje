# Suite de certificación de seguridad de Vega v0

Esta suite es una barrera de regresión obligatoria, no una certificación formal ni
una demostración matemática de ausencia de errores. Su contrato es conservador:
un caso cuya seguridad no pueda verificarse debe fallar en compilación. No se
permite convertir un caso negativo en positivo, eliminarlo, omitirlo ni debilitar
el verificador para obtener CI verde.

## Cómo se ejecuta

El job obligatorio `quality` ejecuta `tests/seguridad/run-security.sh` después
de compilar el compilador. El runner:
1. exige que cada fixture negativo sea rechazado por Vega;
2. compila y ejecuta fixtures positivos con ASan y UBSan y compara su salida;
3. verifica fallos de runtime mediante panic controlado, nunca por señal o sanitizer;
4. ejecuta pruebas generativas deterministas de ownership;
5. instrumenta el runtime C y comprueba que TSan detecta una carrera intencional;
6. compila/ejecuta los ejemplos Vega clasificados explícitamente.
7. audita 32 programas escalares generados y todos los fixtures positivos históricos contra oráculo Python y backend C;
8. ejecuta el corpus positivo también bajo ASan/UBSan y compara ASM cuando el fixture está soportado;
9. reduce y conserva fallos de backend, compilación sanitizer y ejecución sanitizer;
10. reejecuta el corpus versionado de regresiones.


## Matriz de reglas y evidencia

| Regla / propiedad | Casos positivos | Casos negativos / límite | Evidencia |
|---|---|---|---|
| Movimiento de valores propietarios | uso de valores vivos, retorno y transferencia válida | `uso_despues_de_mover`, `movimiento_condicional`, `mover_prestamo` | fixtures y tests Rust |
| Mutabilidad | reasignación de `var`, parámetro `mut` | `inmutable`, `alias_mutable` | fixtures y tests Rust |
| Exclusividad en llamadas | lecturas compartidas repetidas; campos disjuntos | raíz/campo solapados, mismo campo, mut+read | tests Rust y generador |
| Movimiento parcial de campos | mover un campo y usar hermanos; reinicializar el campo; campos `Copy` y anidados | leer el campo movido; mover la raíz parcialmente movida; índice dinámico | tests Rust + fixtures ASan/UBSan |
| Préstamos persistentes | lectura y liberación tras último uso | escritura mientras el préstamo sigue vivo | tests Rust de checker |
| Flujo de control | rama que termina, estado válido tras merge | movimiento condicional, movimiento en bucle | tests Rust |
| Bucles | estado estable sin movimiento | movimiento posible en iteración | punto fijo + tests Rust |
| Vistas y `from` | origen válido; mutación después del último uso | mutación antes del último uso; orígenes alternativos en ramas | tests Rust |
| Llamadas indirectas | alias local con firma conocida | llamada indirecta sin firma y alias mutable | tests Rust |
| Option / Result | casos válidos y exhaustividad | unwrap inválido y match no exhaustivo | fixtures + typeck |
| Colecciones | índices y claves válidas; crecimiento | límites y claves inexistentes | fixtures + runtime |
| C generado / runtime | caminos ejecutados instrumentados | panic controlado, ASan/UBSan | runner |
| FFI C ABI v2 | vistas `lg_str_view`, handles opacos, `read/mut/own`, destructores y manifiesto derivado del AST | préstamos de registros con recursos, `mut String`, manifiestos/firma incompatibles | adaptador C ASan/UBSan + CI |
| Concurrencia | detector TSan en escenario C sincronizado | carrera C intencional detectada | solo valida herramienta TSan |
| Equivalencia C/ASM | 32 programas aritméticos + 16 programas CFG con llamadas, ramas y bucles | divergencia contra oráculo o entre backends | subconjunto escalar/CFG compartido |

## Fuzzing diferencial del frontend

`fuzz_differential.py` se ejecuta en el mismo runner obligatorio y usa semilla
fija `0xF022`. Cubre cuatro fases con oráculos independientes acotados:

- **Lexer:** genera secuencias de identificadores, números y operadores; compara
  la cantidad de tokens con un scanner de referencia y prueba entradas inválidas.
- **Parser:** genera funciones válidas desde una gramática pequeña y mutaciones
  sintácticas que deben rechazarse.
- **Typeck:** contrasta programas aritméticos válidos y retornos con tipos
  incompatibles.
- **Checker:** contrasta movimientos parciales seguros de campos hermanos y
  lecturas de campos ya movidos.

Antes de atribuir un rechazo a typeck/checker, verifica que el parser acepte el
programa. Cada invocación tiene timeout; panics, señales y fallos de sanitizer
son fallos de la suite. Ante una divergencia, aplica reducción por eliminación
de tokens o líneas e imprime el caso mínimo reproducible. El corpus y los
oráculos se amplían con cada regresión encontrada; no constituyen todavía una
prueba formal ni sustituyen fuzzing prolongado con corpus externo. Los programas
generados de auditoría también deben pasar el oráculo de recursos antes de
comparar su ejecución C/ASM.

## Pruebas generativas

`generative_ownership.py` usa una semilla fija y solo la biblioteca estándar de
Python. Genera combinaciones de 2 a 8 parámetros y comprueba tres invariantes:
- dos argumentos mutables que designan la misma raíz deben rechazarse;
- múltiples argumentos de lectura de la misma raíz deben aceptarse;
- argumentos mutables con raíces independientes deben aceptarse.

Cada programa generado pasa por el compilador real con `--build`; no se simula
el resultado del checker. La matriz genera 183 programas por ejecución. El número de casos y la semilla se imprimen en CI.
Si una futura modificación cambia el contrato, se debe revisar la matriz y
documentar la razón antes de actualizar los resultados esperados.

El oráculo de recursos añade reinicialización de campos movidos, alias indirectos
encadenados, 12 iteraciones con préstamo y destrucción por iteración, IDs propios
para elementos dinámicos de List/Map, extracción y clear, y comprobación de
liberación en caminos alternativos. La auditoría genera además
12 programas con structs propietarios, parámetros de lectura y operaciones
reales de List/Map; C se ejecuta bajo ASan/UBSan y ASM debe ejecutarlos si los
soporta o rechazarlos con un diagnóstico explícito.

## Validación diferencial y auditoría de programas admitidos

La suite debe verificar los dos lados de la decisión del compilador. Rechazar fixtures inseguros es necesario, pero también se debe demostrar que los programas aceptados cumplen las reglas de propiedad, préstamos y destrucción.

Contrato obligatorio para ampliar la suite:

1. Mantener oráculos independientes para movimientos/propiedad, préstamos/aliasing y destrucción. No deben llamar al checker, al runtime ni a las mismas rutinas internas evaluadas.
2. Generar programas seguros e inseguros de forma reproducible. La clasificación semántica debe proceder del modelo/generador, no del resultado de Vega.
3. Exigir el rechazo de cada programa inseguro demostrado por el oráculo. Cualquier aceptación insegura bloquea CI.
4. Auditar todos los programas aceptados del corpus generado y los positivos escritos a mano: contrastar movimientos, préstamos y destrucción con los oráculos; ejecutar los casos posibles y comprobar efectos, errores, contadores y ausencia de fallos de memoria.
5. Ejecutar cada programa admitido que sea compatible con ambos backends en C y ASM, con entradas equivalentes, y comparar salidas, códigos de terminación, errores controlados y efectos definidos. Los programas no soportados por un backend deben rechazarse explícitamente; no se omiten silenciosamente de la matriz.
6. Ejecutar los binarios C relevantes con ASan/UBSan y los programas Vega concurrentes admitidos con TSan. El test de carrera C aislado sigue siendo solo una comprobación del detector.
7. Reducir cada fallo (aceptación insegura, rechazo incorrecto, divergencia de oráculo, diferencia C/ASM, crash, timeout o sanitizer) y conservar el caso mínimo, semilla y expectativa como regresión permanente.
8. Publicar en CI una matriz requisito → oráculo/generador → prueba → backend/sanitizer → resultado. Ningún punto se marca completo solo por tener documentación.

La auditoría de aceptados es obligatoria: un positivo que compila no es automáticamente correcto. Si no hay oráculo independiente suficiente para una propiedad, debe figurar como pendiente y no puede contarse como certificada.

La reducción de divergencias C/ASM conserva el fallo solo mientras ambos backends
compilen y ejecuten y sus salidas sigan siendo distintas. Para fallos de
compilación ASan/UBSan, el minimizador conserva la misma primera línea de
diagnóstico del compilador C. Esta reducción actual minimiza literales enteros;
no sustituye todavía un reducer estructural por gramática.

## Protocolo para añadir una regla

Para cada regla semántica nueva o corregida:
1. añadir al menos un caso positivo y uno negativo;
2. cubrir ambos órdenes de evaluación, ramas, bucles y salidas tempranas cuando
   la regla dependa del flujo;
3. añadir casos de alias exacto, prefijo, campos disjuntos e índices desconocidos
   cuando intervengan lugares de memoria;
4. comprobar llamadas directas e indirectas y rechazar firmas opacas;
5. probar el C generado bajo ASan/UBSan para los caminos de runtime afectados;
6. mantener un caso mínimo reproducible para cada fallo generativo;
7. ejecutar toda la suite en CI y revisar logs, no inferir éxito.

Los casos generativos deben ser deterministas, acotados en tiempo y reproducibles.
Un fallo debe imprimir el programa que lo provoca para poder convertirlo en
fixture permanente.

## Límites que impiden declarar seguridad total

La suite aumenta cobertura, pero ASan/UBSan solo observan caminos ejecutados.
La revisión actual tampoco debe interpretarse como un borrow checker completo.
Siguen requiriendo implementación y pruebas dedicadas:

- movimientos parciales de campos de enum/variantes y transferencia física zero-copy;
- prueba completa de que cada vista retornada deriva del parámetro indicado por
  `from`, incluidos campos, índices, reasignaciones y caminos de error;
- autenticidad y cumplimiento del contrato por parte del binario externo (la declaración `extern` sigue siendo una frontera de confianza);
- cierre de todos los caminos de escape de vistas (almacenamiento, retorno,
  async/capturas y futuras APIs de hilos);
- destrucción/liberación exactamente una vez para todos los tipos y caminos de
  retorno/error del backend C;
- concurrencia Vega end-to-end. La prueba TSan C no acredita seguridad de Vega;
- fuzzing del lexer/parser/typeck/checker y pruebas diferenciales sistemáticas.

Mientras esas garantías no estén implementadas, Vega no debe declarar seguridad
equivalente a Rust ni habilitar concurrencia segura. Si el compilador no puede
demostrar el modo de acceso, el origen de una vista o la ausencia de alias
incompatibles, debe rechazar el programa en vez de asumir lectura o propiedad.

## Integración

El workflow `.github/workflows/ci.yml` ejecuta esta suite dentro del job
`quality` en cada PR hacia `main`. El ruleset de `main` debe exigir el check
`Formato, Rust y ejemplos Vega`, sin bypass. Ningún resultado local o parcial
sustituye el estado real de GitHub Actions.

`test_regression_pipeline.py` inyecta una expectativa incorrecta controlada,
comprueba que se detecta la divergencia y luego reproduce el fixture
`promotion-control` ya versionado junto con todo el corpus. Las regresiones
reducidas se suben como artefacto de CI; su promoción permanente se hace mediante
un commit revisable en la rama/PR, no mediante pushes automáticos del bot.


## Interoperabilidad FFI C ABI v2

El compilador acepta bloques `extern modulo:` que declaran tipos opacos, registros externos y firmas con modos explícitos `read`, `mut` y `own`. El checker de ownership usa los mismos contratos que el type checker y conserva el análisis de préstamos persistentes, aliasing por proyección, movimientos parciales y liberación al último uso integrado en el pipeline de esta rama.

El backend C implementa ABI v2: handles opacos con destructor obligatorio, transferencia única de propiedad, receptor `own self`, y `read String` mediante `lg_str_view` (puntero constante y longitud, sin bandera de heap). Los préstamos `read/mut` de registros con recursos embebidos y `mut String` se rechazan mientras no exista una vista ABI recursiva segura. CI compila el adaptador C bajo ASan/UBSan y prueba el manifiesto derivado del AST contra una firma incompatible.

La declaración externa sigue siendo una frontera de confianza: Vega verifica el lado llamador, pero no puede demostrar que cualquier biblioteca binaria obedezca el contrato ni que no retenga una vista. Además de C ABI v2, existe un backend Rust nativo inicial con Cargo/rustc y pruebas de integración ejecutables para su subconjunto documentado; no se debe describir como solo diseño ni extrapolar su soporte. C++ continúa como diseño/documentación, sin backend nativo. Los contratos externos asíncronos, callbacks y métodos externos genéricos aún no tienen codegen; `ejemplos/api.lang` verifica el frontend, no genera por sí solo un ejecutable. Consultar `docs/FFI_ABI.md` para el estado exacto por backend.

## Reducer estructural y generación compleja

`structural_reducer.py` se usa directamente por `fuzz_differential.py` cuando
un oráculo detecta una divergencia o un crash. Reduce por unidades de nivel
superior, sentencias/bloques y simplificaciones de literales. Cada candidato se
acepta solo si el predicado original continúa reproduciéndose; el reducer no
redefine la clase de fallo ni sustituye el oráculo. Sus invariantes básicos se
prueban con `test_structural_reducer.py` antes del fuzzing.

`generative_complex_ownership.py` deriva casos de fixtures de regresión ya
revisados por humanos y aplica renombrados consistentes y deterministas. En cada
ejecución compila 25 negativos y 9 positivos con el compilador real: structs y
movimientos de campos, alias mutables, préstamos, iteración/mutación de List y
casos positivos de reinicialización, lectura y colecciones. La semilla es
`0xC011EC7`. Estos casos amplían combinaciones de programas conocidos; no
pretenden sustituir una gramática generativa completa ni un oráculo semántico
independiente para todas las construcciones.

El runner obligatorio ejecuta primero las pruebas unitarias del reducer,
después el fuzz diferencial y luego la generación compleja. Un timeout, un
crash, una aceptación inesperada o un rechazo inesperado bloquean `quality`.
Los fixtures fuente siguen siendo la autoridad de regresión y no se modifican
automáticamente cuando el reducer encuentra un fallo.

## Regresiones minimizadas permanentes

Cuando el fuzzing detecta una divergencia, primero aplica el reducer con el
mismo predicado y guarda el caso mínimo junto con metadatos de modo y resultado
esperado en `tests/seguridad/regresiones/`. `regression_replay.py` reproduce
todos los casos versionados en cada ejecución del gate.

El workflow archiva también los casos nuevos como artefacto incluso cuando el
job falla. Un caso descubierto debe revisarse y promoverse en pareja
`.lang`/`.json` al directorio versionado, corregir el defecto y comprobar
que el replay pasa. No se auto-aceptan fixtures no revisados ni se cambia el
oráculo para hacer pasar CI.


## Generación composicional y oráculos de destrucción

El generador generative_complex_ownership.py conserva los fixtures existentes y
añade una gramática composicional determinista:
- árboles de structs con profundidad 1–3, movimientos de hojas y acceso posterior
  al mismo campo movido o a un hermano disjunto;
- List[String] como recurso real dentro de structs anidados, con movimiento del
  campo propietario y uso posterior válido/inválido;
- préstamos mutables sobre campos anidados, rechazando dos argumentos que
  designan el mismo campo y aceptando campos hermanos disjuntos.

Cada caso pasa por el compilador real. Los positivos deben compilar y los
negativos deben ser rechazados; la semilla se fija para reproducibilidad. Esta
gramática es deliberadamente pequeña y no pretende cubrir todavía todos los
constructores del lenguaje ni sustituir un generador basado en AST tipado.

El fixture destruccion_caminos.lang, ejecutado bajo ASan/UBSan y contabilidad
de asignaciones/liberaciones, ejercita ambos resultados de Result, retornos
tempranos y normales, structs con recursos anidados, List[Envelope] con dos
iteraciones, clear de listas/mapas y liberación al salir de ámbito. El oráculo
exige MEMORY_LIVE=0, además de salida exacta. Esto verifica las rutas ejercitadas
en el fixture; no equivale a una prueba exhaustiva de todos los CFG posibles.


## Oráculo independiente sensible a caminos

`ownership_path_oracle.py` es un modelo de referencia separado del compilador.
El generador lo invoca para cada familia de fixtures y cada caso anidado antes
de comparar la aceptación real de Vega. El modelo sigue estados por identidad
de propietario (`live`, `moved`, `dropped`), préstamos activos (`read`/`mut`)
y número de destrucciones por propietario.

El explorador enumera ambas alternativas de cada rama, y para cada bucle
comprueba todos los conteos desde cero hasta el máximo configurado. Las salidas
normales y los `return` ejecutan limpieza independiente: terminan préstamos
locales y destruyen cada propietario que siga vivo exactamente una vez. Una
operación inválida en cualquier camino hace fallar el oráculo, aunque otro
camino sea válido.

La matriz conectada al generador incluye: movimiento condicional y uso posterior,
lecturas repetidas en varias iteraciones, ramas dentro de bucles, bucles anidados
(con 13 combinaciones de iteración), movimiento seguido de uso después del bucle,
retorno temprano con préstamos activos, préstamo que impide destruir, fin de
préstamo seguido de destrucción, alias mutable y doble destrucción.
Los modelos de cada familia de fixtures se contrastan con la decisión del
compilador; no se usa el diagnóstico de Vega para decidir si el modelo es seguro.

Este oráculo es una especificación ejecutable acotada: enumera ramas anidadas y
bucles anidados dentro del límite indicado, pero no extrae todavía el CFG interno
ni demuestra exhaustividad para ciclos sin cota. La contabilidad ASan/UBSan
existente sigue siendo un oráculo de runtime complementario, no un sustituto del
seguimiento por camino. El generador empareja 22 negativos y 15 positivos con
modelos independientes; también ejecuta el fixture de destrucción con retornos,
iteraciones y recursos anidados.
