# Certificación integral de seguridad de Vega

Este documento define el objetivo de aceptación para cerrar la seguridad de memoria y concurrencia de Vega. Complementa `ESPECIFICACION_V0.md`; no cambia la sintaxis ni convierte una capacidad planificada en una garantía implementada.

La futura verificación matemática de propiedades y transformaciones se define en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md). No sustituye este gate de seguridad: tests, sanitizers y auditorías de este documento no son pruebas matemáticas, y certificados formales tampoco eliminan hipótesis sobre bibliotecas FFI, toolchains, runtime o hardware. El inicio de implementación VFV depende del cierre P0 y está fijado en [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md).

## Regla de aceptación global

El compilador solo acepta una operación si puede demostrar su semántica mediante:
- una declaración y firma verificable del programa;
- un contrato externo explícito, validado y aplicable a esa llamada;
- una regla intrínseca del lenguaje con implementación y pruebas.

Está prohibido inferir que una llamada desconocida es de lectura, que un tipo desconocido es Copy, que una operación no mueve memoria o que una vista no escapa. La ausencia de información es un error de verificación. No se permiten excepciones basadas solo en el nombre de un método.

## 1. Llamadas y contratos verificables

- Resolver llamadas directas, indirectas, métodos, funciones de módulo y constructores.
- Rechazar toda llamada sin firma verificable.
- Los contratos externos deben identificar el símbolo exacto y declarar tipos de receptor/parámetros/retorno, modos `read`, `mut` o `own`, efectos de mutación y relación `from` cuando retornen vistas.
- No se admiten comodines por nombre de método ni contratos que se apliquen a símbolos ambiguos.
- Validar aridad, tipos, modo de cada argumento y consistencia de `from` antes de ownership.
- Mantener los contratos separados de las heurísticas del checker y someterlos a tests positivos y negativos.

## 2. Movimiento parcial de campos

- Mantener estado de inicialización por lugar: raíz, campos anidados y variantes.
- Mover un campo no-Copy sin marcar como movidos los campos hermanos disjuntos.
- Rechazar lectura, préstamo o movimiento de un campo ya movido.
- Permitir reinicializar un campo movido si el binding y el contexto permiten mutación.
- Un movimiento del valor completo requiere que todos los componentes estén disponibles.
- Unir estados por campo en ramas, match, bucles y salidas tempranas.
- No permitir movimiento parcial a través de referencias prestadas ni proyecciones cuya identidad no pueda demostrarse.

## 3. Contratos externos

- Los contratos deben ser versionados, deterministas y validados por el compilador.
- Deben cubrir funciones de módulo, métodos, callbacks y funciones indirectas.
- Los tipos opacos no se convierten en `Dyn` compatible con cualquier tipo para después aceptar el programa: sin contrato se rechazan.
- El contrato no puede afirmar `read` si el efecto real puede mutar, consumir, retener o devolver una referencia al argumento.
- Los ejemplos de APIs externas solo son positivos si todos sus símbolos tienen contratos completos.

## 4. Vistas y escapes

- Cada vista mantiene el conjunto exacto de orígenes posibles y el préstamo que los protege.
- `from` debe nombrar un parámetro existente y el retorno debe derivar de ese parámetro en todos los caminos.
- Rechazar almacenamiento en structs, enums propietarios, colecciones, globals, closures, futures, tareas e hilos.
- Rechazar retornos sin `from`, vistas derivadas de temporales y vistas que sobrevivan al origen.
- Modelar campos, índices, alias, reasignaciones, ramas, bucles, `?`, errores y retornos tempranos.
- Liberar el préstamo en el último uso solo si el análisis de flujo demuestra que no existe uso posterior.

## 5. Liberación y destrucción

- Definir una política única de destrucción para cada tipo propietario y cada valor parcialmente inicializado.
- Liberar exactamente una vez en todos los caminos: retorno normal, retorno temprano, error, `?`, rama, bucle y panic controlado.
- No liberar campos movidos; destruir únicamente los campos que sigan inicializados.
- Evitar doble liberación, use-after-free, fugas y destrucción de valores no inicializados.
- Probar el C generado bajo ASan/UBSan y contrastar contadores de creación/destrucción con expectativas exactas.
- Auditar el runtime y el codegen, no solo el checker.

## 6. Fuzzing diferencial y reducción

- Generar entradas válidas e inválidas para lexer, parser, typeck y checker.
- Comparar lexer/parser contra un oráculo de referencia independiente o propiedades invariantes especificadas; comparar typeck/checker con un intérprete/oráculo de reglas reducido.
- Aplicar mutaciones estructurales y generación basada en gramática, con semillas reproducibles.
- Reducir automáticamente cada fallo a un caso mínimo y guardar la regresión como fixture.
- Imponer límites de tiempo, memoria, profundidad y tamaño; los cuelgues y panics del compilador cuentan como fallos.
- Incluir corpus de límites: Unicode, indentación, anidamiento, literales, genéricos, alias, proyecciones, ramas y bucles.

## 7. Concurrencia Vega end-to-end

- Implementar y verificar `Send` de forma estructural y conservadora.
- Definir transferencia de propiedad a hilos, `Shared[T]`, `Weak[T]` y sincronización con contratos verificables.
- La mutación compartida exige una primitiva de sincronización reconocida y comprobada.
- Rechazar el envío de vistas, préstamos locales y valores que contengan componentes no-`Send`.
- Generar C desde programas Vega concurrentes reales y ejecutar esos mismos programas bajo TSan.
- Incluir positivos sincronizados, negativos de carrera/aliasing, transferencia no-`Send`, ciclo de vida y destrucción.
- Una prueba C aislada de TSan solo valida el detector; no es evidencia de concurrencia segura de Vega.

## 8. Validación independiente de aceptación y equivalencia de backends

La certificación debe revisar tanto los programas que el compilador rechaza como, de forma sistemática, los que acepta. Una suite de negativos solo detecta algunos falsos negativos del compilador; no demuestra que los programas admitidos sean seguros ni que su ejecución respete la semántica de Vega.

Requisitos obligatorios:

- **Oráculos independientes:** mantener modelos de referencia separados del checker y del runtime bajo prueba para movimientos/propiedad, préstamos/aliasing y destrucción. Los oráculos deben expresar reglas explícitas, no reutilizar las mismas funciones internas que se están verificando. Registrar qué propiedades y límites cubre cada oráculo.
- **Generación segura e insegura:** generar programas Vega a partir de gramáticas y modelos de estado. Clasificar cada caso por la semántica del generador; incluir movimientos, préstamos compartidos y mutables, alias exactos y solapados, campos disjuntos, ramas, bucles, retornos, errores y destrucción. La clasificación no debe depender de la respuesta del compilador.
- **Rechazo de inseguros:** todo programa generado cuya violación esté demostrada por el oráculo debe ser rechazado. Un programa inseguro aceptado es un fallo bloqueante de certificación.
- **Auditoría de aceptados:** todo programa que el compilador acepte debe contrastarse con el oráculo y ejecutarse cuando tenga semántica ejecutable. Comprobar que no hay movimientos inválidos, préstamos incompatibles, usos después de mover, dobles destrucciones, fugas ni divergencias de comportamiento. Revisar también positivos escritos a mano y corpus histórico; no limitar la revisión a los casos generados recientemente.
- **Equivalencia C/ASM:** para cada programa admitido soportado por ambos backends, ejecutar los binarios con las mismas entradas y comparar resultado observable, salida, errores controlados y efectos definidos. Usar casos diferenciales y un oráculo semántico cuando esté disponible. Un backend que todavía no soporte una construcción debe declararla no soportada/rechazarla; no se cuenta como equivalencia. Nunca comparar solo compilación exitosa.
- **Sanitizers:** ejecutar C generado bajo ASan/UBSan para los caminos positivos y negativos de runtime relevantes. Ejecutar programas Vega concurrentes admitidos, generados por el backend, bajo TSan. Una prueba C aislada que demuestra que TSan detecta una carrera no sustituye esta obligación.
- **Reducción y regresiones:** reducir automáticamente cada divergencia, aceptación insegura, rechazo incorrecto, fallo de sanitizer, crash, timeout o diferencia C/ASM a un caso mínimo reproducible. Guardar el caso, la semilla, la configuración y el resultado esperado como regresión permanente; ejecutar todo el corpus en CI.
- **Trazabilidad:** cada requisito debe enlazarse con su generador/oráculo, fixture o prueba ejecutable, comando de ejecución y job obligatorio de CI. Los resultados deben distinguir claramente implementado, ejecutado y certificado.

Los oráculos deben incluir pruebas de autoconsistencia y casos conocidos para evitar que un defecto compartido entre generador y oráculo produzca una falsa certificación. Cuando no exista un oráculo fiable para una propiedad, esa propiedad queda pendiente: no se sustituye por la salida del compilador ni por una comparación C/ASM aislada.

## Una sola pasada de CI

El job obligatorio de calidad debe ejecutar, en este orden:

1. Formato, compilación, Clippy y tests Rust.
2. Pruebas positivas y negativas de lexer/parser/typeck/checker.
3. Tests de contratos externos y llamadas directas/indirectas.
4. Pruebas de movimiento parcial y reinicialización por campo.
5. Pruebas de vistas y escapes en todos los caminos de flujo.
6. Auditoría de destrucción con contadores y C generado bajo ASan/UBSan.
7. Fuzzing determinista con reducción y corpus de regresiones.
8. Generación segura/insegura con oráculos independientes de movimientos, préstamos y destrucción; rechazo de inseguros y auditoría de todos los aceptados.
9. Ejecución diferencial C/ASM de los programas admitidos compatibles con ambos backends, comparando resultados observables.
10. Compilación y ejecución de programas Vega concurrentes admitidos bajo TSan; la prueba C aislada no sustituye esta etapa.
11. Ejemplos Vega: cada ejemplo se clasifica y todos los positivos se compilan; los ejecutables finitos se ejecutan.

Cualquier etapa fallida bloquea el job. No se omiten suites por plataforma sin un motivo documentado y una alternativa equivalente. No se marca un frente como completado por tener solo documentación o tests aislados.

## Estado de implementación

**Implementado en código, pendiente de ampliar cobertura:**
- El checker rechaza llamadas sin firma verificable; ya no asume lectura ni decide mutación por el nombre del método.
- Los métodos propios se resuelven por tipo concreto; las llamadas indirectas requieren alias con firma conocida.
- Los contratos externos se parsean desde `contracts/externals.vgc`, con símbolo exacto, tipos de parámetros/retorno, modos `read`/`mut`/`own`, modo de receptor y origen de vistas.
- Typeck comprueba los tipos declarados por esos contratos y ownership aplica sus modos. Los contratos sin tipos/modos completos, ambiguos o con comodines se rechazan.
- La suite incluye regresiones para consumo `own` externo y vistas cuyo origen es el receptor, tanto antes como después del último uso.
- Los movimientos parciales de campos se rastrean por proyección, se unen en ramas y bucles, permiten reinicialización y rechazan índices dinámicos y movimientos a través de préstamos.
- El backend C materializa actualmente una proyección propietaria mediante clonación: el checker invalida lógicamente el campo origen y el destructor del struct sigue liberando el original; reinicializar el campo reemplaza y destruye el original una sola vez. No es todavía una transferencia física zero-copy.
- El runtime usa un contador de asignaciones/liberaciones activable con `LG_TEST_MEMORY_ACCOUNTING`; el runner comprueba saldo cero con ASan/UBSan tras `?`, retornos tempranos, ramas, structs, List y Map.

**Pendiente de implementación y evidencia:**
- Cierre exhaustivo de escapes de vistas en todos los contenedores, ramas, bucles, errores y transferencias.
- Auditoría exhaustiva de destrucción exactamente una vez en todos los caminos de control, tipos y recursos de red/archivos; el contador actual cubre un corpus representativo, no todos los caminos.
- Ampliar el corpus diferencial y mantener fuzzing prolongado/property-based para lexer, parser, typeck y checker. La cobertura determinista actual añade alias indirectos, 12 casos de structs/colecciones/préstamos y 16 casos CFG C/ASM; el minimizador de backend y sanitizer reduce literales enteros y conserva expectativas reproducibles. Sigue pendiente un reducer estructural por gramática, más semillas y fuzzing prolongado.
- Propiedad compartida y sincronización Vega end-to-end (`Shared`, `Weak`, `Mutex`, transferencia a hilos y ciclo de vida).
- TSan de extremo a extremo sobre programas Vega generados; el TSan C aislado actual solo valida el detector.
- El bound `T: Send` ya se comprueba estructuralmente y rechaza tipos externos opacos sin contrato; esto no habilita todavía concurrencia ni afirma que Shared/Mutex sean seguros.

La suite existente de ownership y TSan C se conserva, pero no sustituye ninguna de estas obligaciones. La certificación global solo se declara cuando cada frente tiene implementación, regresiones positivas/negativas, generación de casos y ejecución en la misma pasada obligatoria de CI.
