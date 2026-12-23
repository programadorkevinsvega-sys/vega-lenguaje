# Auditoría de consistencia del sistema de tipos

> **Informe histórico, no estado vigente.** Esta auditoría describe exclusivamente el commit indicado abajo (`491a06c`). Sus observaciones sobre List[String], MapClone, los emisores escalares y los límites de backend pueden haber quedado obsoletas. Para el estado actual, usar [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md), [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md), [IR_VEGA_V0.md](IR_VEGA_V0.md) y [contratos_tipos.md](contratos_tipos.md). Las secciones siguientes se conservan como registro de hallazgos históricos y no deben citarse como afirmaciones sobre el código actual.

- **Rama auditada:** \`feature/phase-1-1-owner-model-completion\`
- **PR:** #10, abierto como Draft
- **Commit base de la auditoría:** \`491a06ceb7cda2f15dcb175a6f6bff7fa1248a20\`
- **Alcance:** documentación frente a AST/parser, typeck, ownership checker, IR/lowering, layouts/Drop, Resource SSA, backends C/ASM, runtime y fixtures.
- **Cambios de implementación:** ninguno. Este informe registra evidencia y deuda; no modifica semántica ni habilita tipos.

## 1. Resultado ejecutivo

La documentación ya distingue correctamente diseño, contrato y soporte en varios apartados, especialmente para String, Map, colecciones y backends. Sin embargo, la ampliación reciente de ocho familias todavía no puede considerarse una certificación de que las ocho estén implementadas. La inspección del código confirma que el soporte está concentrado en Option/Result, String/str, List/Map y el modelo de propiedad; las demás familias son en gran parte catálogo o contratos futuros.

Los principales hallazgos que requieren atención son:

1. Las longitudes siguen tipadas como \`Int\`, no \`UIntPtr\`.
2. El soporte de List no coincide entre las capacidades declaradas por helpers, los emisores reales y el inventario: en C, \`List[String]\` puede entrar en el predicado general, pero el emisor de mutaciones exige \`List[Int]\`.
3. Shared/Weak/Mutex son nombres reconocidos por typeck, pero el validador de layouts no los registra como builtins y no hay runtime/backends completos.
4. Array, Tuple y Range no tienen construcciones fuente completas; Box y los tipos nominales de dominio tampoco están registrados como builtins.
5. Los tipos numéricos de anchura fija aparecen en el registro, pero las operaciones aritméticas del type checker solo aceptan Int y Float.
6. C y ASM no ofrecen soporte general para Struct/Enum, Result, closures ni async; el reconocimiento frontend no debe confundirse con ejecución.
7. La documentación normativa nueva repite parte de los contratos anteriores y contiene algunas formulaciones que pueden hacer parecer disponible un tipo que sigue siendo planificado.

## 2. Auditoría familia por familia

### 2.1 Algebraicos: Option, Result, Struct y Enum

**Evidencia positiva**
- \`src/ast.rs\` y \`src/parser.rs\` incluyen declaraciones Struct/Enum y patrones de variantes.
- \`src/typeck.rs\` registra Option[T] y Result[T,E] como enums builtin con Some/None y Ok/Err; implementa comprobación de exhaustividad y propagación \`?\`.
- El type checker soporta Struct/Enum definidos por el usuario y parámetros genéricos.
- \`src/drop_glue.rs\` valida layouts de Struct/Enum y construye planes recursivos de destrucción.
- Hay fixtures positivos y negativos para Option/Result, incluyendo match no exhaustivo y unwrap de None/Error.

**Límites observados**
- El soporte de frontend no implica soporte backend general. \`resource_c_codegen::support_error\` rechaza declaraciones fuente Struct/Enum en el backend C Resource SSA actual.
- La ruta ASM escalar rechaza Struct/Enum; la ruta ASM de String/Map tampoco es un backend general de agregados.
- Option tiene soporte en especializaciones concretas, por ejemplo resultados de List[Int]/Map y algunos payloads admitidos por los emisores. No se debe elevar eso a soporte universal.
- Result está presente en el frontend y en fixtures; no se ha demostrado una implementación C/ASM general para cualquier T/E, ABI y composición.

**Estado auditado:** frontend reconocido; layout/Drop parcial; backend parcial y condicionado a especialización. Certificación general de Option/Result y de Struct/Enum: pendiente.

### 2.2 Agregados y vistas: Array, Tuple, Slice y Range

**Evidencia**
- El AST fuente contiene expresiones List y Map, pero no nodos de tupla ni de array de longitud fija.
- \`TypeRef\` representa nombres y argumentos de tipo; no representa argumentos constantes enteros como N de \`Array[T,N]\`.
- El parser de tipos solo lee identificadores y argumentos de tipo. No existe sintaxis de Range en el AST.
- Slice aparece en el registro del type checker y se clasifica como vista. \`ir_lowering.rs\` lo traduce a \`LayoutType::View\`; \`drop_glue.rs\` rechaza almacenar una vista en un layout propietario.

**Estado auditado**
- Array[T,N], Tuple y Range: diseño/contrato documental, no tipos fuente integrales.
- Slice[T]: nombre reconocido como vista, pero sin API general de slicing/iteración ni soporte backend integral.
- No confundir List[T] dinámica con Array[T,N] de tamaño fijo.

### 2.3 Colecciones dinámicas

**List**
- Typeck/checker reconocen len, is_empty, push, pop, get, contains, clear y clone.
- Resource SSA tiene operaciones de asignación/inserción/mutación y C/ASM tienen runtimes especializados.
- El checker clasifica List.get como resultado propietario; la firma Option[T] no define por sí sola préstamo o clonación genérica.
- C tiene un camino de lectura/get para List[Int]. El emisor C de mutaciones valida expresamente \`List[Int]\` en \`emit_list_mutation\`.
- Hay una discrepancia de capacidad: \`is_supported_list\` contempla elementos Int, Bool, String y colecciones anidadas, y hay código para List[String]; sin embargo, el emisor de mutaciones C comprueba \`is_list_i64\`. El fixture \`tests/seguridad/positivos/estres_colecciones.lang\` contiene \`List[String]\` con push. El runner de seguridad compila todos los fixtures positivos con \`--emit-c\`. Por tanto, existe una inconsistencia de alta confianza entre el predicado de capacidad y la ruta real de emisión que debe resolverse/validarse contra el log de CI antes de declarar List[String] soportada en C.
- ASM permite inserción de listas para tipos que pasan \`is_supported_list_type\`, pero su ruta de mutación solo implementa Push; no equivale a la API completa de List.

**Map**
- Resource SSA define MapInsert, MapRead y MapMutate para operaciones concretas.
- C/ASM admiten claves Int/String y subconjuntos recursivos de valores; el soporte no cubre el producto cartesiano completo.
- Map.get/keys/values crean resultados propietarios mediante clonación. El type checker no expresa aún cotas intrínsecas generales Clone/Hash/Eq que cubran todas las especializaciones.
- MapClone no tiene instrucción Resource SSA propia; el método puede ser reconocido por checker/typeck sin estar disponible en los backends.
- Set, SortedMap, SortedSet y Deque no figuran en BUILTIN_TYPES ni tienen implementación equivalente conectada a Resource SSA.

**Estado auditado:** List/Map parciales y por especialización; restantes colecciones como diseño/roadmap. La documentación debe nombrar cada operación y tipo admitido por backend, no solo el contenedor.

### 2.4 Propiedad y concurrencia: Box, Shared, Weak, Mutex y Future

- \`src/typeck.rs\` incluye Shared, Weak y Mutex en BUILTIN_TYPES; Future se registra aparte para el retorno de async fn.
- Box no aparece en el registro builtin.
- \`src/drop_glue.rs\` valida aridad builtin para Option, List, Future, Result y Map, pero no para Shared, Weak ni Mutex. Un campo Shared/Weak/Mutex dentro de un layout puede ser rechazado por falta de builtin/layout conocido.
- \`src/resource_ir.rs\` reconoce esos nombres al clasificar tipos propietarios, pero no hay una implementación completa de contadores, sincronización, guards o ciclo de vida concurrente en los runtimes C/ASM inspeccionados.
- \`src/typeck.rs\` acepta async fn/await y representa su retorno como Future[T]. \`drop_glue.rs\` modela Future con Drop diferido hasta que exista state machine async.
- Los backends C/ASM rechazan async/await; no hay poll/waker, scheduling ni cancelación runtime implementados.

**Estado auditado:** nombres y algunas reglas frontend reconocidos; Box no registrado; Shared/Weak/Mutex sin layout/runtime integral; Future reconocido para typeck, con layout/Drop diferidos y sin ejecución async en C/ASM.

### 2.5 Nominales y tipos de dominio

- Char y Unit están registrados en typeck. Never existe como tipo interno de divergencia, no como tipo builtin fuente ordinario.
- Byte, Color, Pixel, Duration y Angle no están en BUILTIN_TYPES.
- AST/parser no contiene declaración de alias de tipo. La distinción formal entre alias transparente y tipo nominal no está implementada como construcción fuente.
- Struct/Enum definidos por usuario crean tipos nominales, pero el backend C Resource SSA y ASM no tienen soporte general de sus declaraciones.

**Estado auditado:** Char/Unit parciales como escalares; Never interno; alias, Byte y tipos de dominio son pendientes de frontend/ABI/runtime.

### 2.6 Numéricos avanzados y representación binaria

- BUILTIN_TYPES registra Int8/16/32/64, UInt/UInt8/16/32/64, Float/Float32/Float64, Bool y Char. Int128, UInt128, IntPtr y UIntPtr no están registrados.
- \`require_numeric\` en typeck acepta únicamente Int y Float. Que un nombre como Int32 o Float32 esté registrado no significa que tenga operadores aritméticos.
- Los literales enteros se representan como i64 y los flotantes como f64; no hay literal Char ni sufijos tipados en el AST mostrado.
- \`verified_ir::BinarySemantics\` contempla Integer Checked/Wrapping y FloatIeee. La ruta ASM escalar verifica overflow checked para suma/resta/multiplicación/negación y rechaza división/resto en su subconjunto.
- BigInt/BigUInt, Float16/BFloat16/Float128, Decimal, Rational, Complex y tipos empaquetados no están registrados como tipos fuente.

**Estado auditado:** escalares de anchura fija reconocidos parcialmente, con aritmética solo Int/Float; los formatos avanzados siguen siendo diseño documental. No declarar paridad C/ASM para Float ni para anchuras no soportadas.

### 2.7 Científicos, geométricos y multidimensionales

No se encontraron tipos fuente builtin Quantity, Point, VectorN, Matrix, Tensor o NDArray en typeck/AST ni lowering específico de shape/strides/broadcasting. El lowering de layouts solo conoce los escalares básicos, String/str y tipos nominales declarados; no hay representación fuente ni runtime científico conectado.

**Estado auditado:** contratos y catálogo planificados. Tensor no implica SIMD, GPU, kernels ni autodiff.

### 2.8 Funcionales y asíncronos

- Parser y AST tienen Lambda; typeck produce Type::Fn y lowering crea una expresión Lambda en la IR frontend.
- La expresión Lambda inspeccionada conserva parámetros y cuerpo, pero no materializa un entorno explícito de capturas en esa estructura.
- Los backends C/ASM rechazan closures/lambdas como valores ejecutables generales.
- Async fn/await son reconocidos por parser/typeck y aparecen en IR frontend, pero los backends C/ASM rechazan async; Future tiene Drop diferido.
- No hay sintaxis/AST ni runtime de generadores/streams.

**Estado auditado:** funciones declaradas y lambdas reconocidas parcialmente en frontend; closures completas, generadores, streams y async ejecutable pendientes.

## 3. Contradicciones y duplicaciones documentales

1. **Longitudes:** la norma fija UIntPtr, pero checker/typeck y runtime usan Int/int64_t. Está correctamente señalado en varias secciones, pero debe tratarse como una única deuda transversal y no repetirse con textos que parezcan decisiones distintas.
2. **List[String] en C:** el inventario y BACKENDS describen C como List[Int] en el subconjunto directo; el helper de tipos permite List[String], pero la ruta de mutación C solo acepta List[Int]. El fixture de estrés incluye List[String]. Hace falta resolver si el soporte esperado es solo inserción en Map/proyecciones o si también debe ser una List de primer nivel.
3. **Deque:** aparece en la familia de colecciones como tipo de contrato, pero no está registrado como builtin. Debe etiquetarse explícitamente como propuesta futura en cada tabla normativa.
4. **Option/Result:** el frontend completo y la especialización de algunos payloads no deben presentarse como soporte universal en C/ASM.
5. **Shared/Weak/Mutex:** el registro en typeck y la clasificación de Resource SSA no bastan; el validador de layouts no los conoce como builtins.
6. **Future:** está registrado como retorno async, pero no tiene layout/Drop ejecutable ni backend async. No describirlo como runtime disponible.
7. **Alias nominales:** el contrato diferencia alias y nominal, pero el AST no tiene declaración de alias. Es una decisión normativa aún no representada por sintaxis.
8. **Secciones repetidas:** \`contratos_tipos.md\` ya tiene contratos detallados en secciones 4–8 y reconciliación en sección 10; la nueva sección 13 vuelve a describir los mismos invariantes. \`INVENTARIO_TIPOS.md\` sección 18 y \`tipos.md\` sección 522 también repiten parte del resumen. Recomiendo dejar una sola fuente normativa por contrato y convertir los resúmenes repetidos en enlaces/estado breve, para evitar que las copias diverjan.

## 4. Estado de CI observado

Para el commit base \`491a06c\`, ambos runs consultados terminaron en **failure**:

- Run 49352663389: fallaron Pruebas Rust, Seguridad y regresiones, Ejemplos Vega y quality.
- Run 49352644947: fallaron Pruebas Rust, Seguridad y regresiones, Ejemplos Vega y quality.
- En ambos, Formato/compilación, Clippy, Backends C/ASM y ABI C/Rust aparecen exitosos.

El resumen de GitHub confirma los jobs fallidos, pero no expone en la respuesta consultada las líneas concretas de stdout/stderr de las pruebas. Por eso este informe no atribuye esos fallos a una causa única. La discrepancia List[String] descrita arriba es un hallazgo estático que debe contrastarse con los logs y no una afirmación de que explique por sí sola todas las fallas.

## 5. Prioridad de resolución

| Prioridad | Hallazgo | Acción recomendada |
|---|---|---|
| P0 | CI rojo en Rust, seguridad y ejemplos | Recuperar los diagnósticos exactos de los jobs antes de cambiar semántica o fixtures. |
| P1 | List[String] capability predicate vs C mutation emitter | Definir el subconjunto intencionado y alinear emitter, pruebas y docs. |
| P1 | Longitudes Int vs UIntPtr | Tratar como una única migración transversal coordinada; no cast implícito. |
| P1 | Shared/Weak/Mutex sin layout/runtime | Mantener como no habilitados y bloquear composiciones que requieran layout. |
| P1 | Result/Struct/Enum y agregados sin soporte backend general | Separar reconocimiento frontend, layout/Drop y ejecución backend por especialización. |
| P2 | Alias, Byte, nominales y dominio | Aprobar sintaxis/identidad/conversiones antes de registrar nombres. |
| P2 | Numéricos avanzados y científicos | Mantener diseño y formatos como planificados; no habilitar operaciones por nombre. |
| P2 | Closures/async/generadores | Definir entorno de capturas, state machine, cancelación y Drop antes del backend. |
| P2 | Duplicación documental | Consolidar la fuente normativa y mantener inventario/roadmap como resúmenes enlazados. |

## 6. Regla de esta auditoría

Esta auditoría no autoriza cambios de código ni declara cerrada ninguna familia. Antes de ampliar soporte, cada tipo debe pasar por: sintaxis/parser, typeck, ownership/loans, IR verificada, layout/Drop, Resource SSA cuando corresponda, backend/target, pruebas positivas y negativas, y CI. Una familia puede estar normativamente especificada y seguir sin estar implementada.
