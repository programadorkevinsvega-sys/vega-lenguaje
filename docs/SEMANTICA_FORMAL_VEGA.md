# Semántica formal de Vega

> **Objetivo normativo para VFV.** Este documento fija qué hay que formalizar y cómo mantener correspondencia con la semántica aprobada de Vega. No declara que las reglas descritas estén mecanizadas o demostradas todavía. La especificación de lenguaje vigente continúa siendo [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md).

## 1. Criterio de fidelidad

La formalización explica las reglas normativas que Vega ya tiene. No resuelve una limitación accidental de frontend/IR/backend inventando una regla permisiva; tampoco convierte un diseño futuro en soporte actual. Si la especificación deja una cuestión sin decidir, se anota como pendiente y las construcciones dependientes permanecen rechazadas conforme a las reglas vigentes.

La semántica formal será un modelo matemático de referencia para pruebas y teoremas. El pipeline ejecutable sigue usando una sola AST, una sola Verified IR/Resource SSA canónica y los hechos tipados/ownership ya verificados. Una representación matemática auxiliar de estados no se usa para generar código ni introduce una ruta de compilación.

La semántica de concurrencia, aceleradores y reconstrucción de herramientas se formaliza por extensiones dependientes dentro de este mismo modelo: [COMPUTACION_PARALELA_VEGA.md](COMPUTACION_PARALELA_VEGA.md), [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md) y [VEGA_VERIFIED_BOOTSTRAP.md](VEGA_VERIFIED_BOOTSTRAP.md). Sus operaciones siguen pendientes de reglas y teoremas, y no se incorporan por esta referencia.

## 2. Juicios y contextos

La primera formalización (VF1) definirá juicios para un subconjunto existente, por ejemplo:

```text
Γ ⊢ e : τ                 tipado de una expresión
Γ ⊢ s ok                  tipado/validación de una sentencia
Σ ⊢ M ok                  validez del módulo y de sus firmas
⟨e, σ⟩ → ⟨e', σ'⟩         paso operacional
⟨f, args, σ⟩ ⇓ outcome     comportamiento de una llamada que termina
```

`Γ` contendrá bindings, tipos y mutabilidad que Vega permite. Los contextos de contratos externos, declaraciones, traits y funciones importadas solo incorporarán hechos cuyo contrato sea explícito. El juicio de tipo no deduce ownership a partir de nombres ni concede garantías sobre bibliotecas externas.

El juicio de ownership se formalizará luego sobre los lugares e identidades del frontend/IR actuales: raíz LocalId, proyecciones de campo/variante, estados inicializado/movido, préstamos identificados por LoanId y propietarios identificados por OwnerId/ValueId. El significado se alineará con [OWNERSHIP_CFG_V0.md](OWNERSHIP_CFG_V0.md) y [RESOURCE_SSA_OWNER_MODEL.md](RESOURCE_SSA_OWNER_MODEL.md); no se reemplazarán esos contratos.

## 3. Sintaxis abstracta

La gramática concreta y la AST se formalizarán en el orden que permita VF1. El núcleo escalar incluirá literales, variables, funciones, llamadas, operaciones ya implementadas, condicionales y retornos. Después se agregarán expresiones y sentencias de las familias documentadas, con una correspondencia explícita a nodos AST.

La prueba fuente-parser deberá establecer que el parser produce exactamente una estructura abstracta correspondiente a la entrada aceptada y que entradas inválidas se rechazan. El estado actual no tiene todavía una especificación formal completa de tokens, precedencia, errores ni codificación de posiciones; esa etapa queda pendiente.

## 4. Tipos y evaluación

El formalismo conserva los tipos canónicos descritos en [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md) y [contratos_tipos.md](contratos_tipos.md). Entre las reglas relevantes están `Int = i64`, `UInt = u64`, `Float = f64`, la ausencia de promociones implícitas, `String` propietario, `str` vista prestada, `Option`/`Result` como sumas discriminadas, y rechazo conservador cuando faltan pruebas de tipo, layout o backend.

La semántica de enteros debe expresar el overflow checked definido por Vega: una operación que excede la representación no envuelve silenciosamente y produce el fallo controlado establecido en el contrato. Las operaciones flotantes deben especificar IEEE-754 para los tipos implementados. No se generalizan reglas a familias aún pendientes.

Una semántica operacional de expresiones debe especificar orden de evaluación, llamada, retorno, mutación, salida observable y estados de error. Las transiciones de programa distinguen al menos:

- Terminación normal con resultado.
- Retorno de una variante `Result`, que es un resultado de la función y no por sí mismo un panic.
- Fallo/trap/panic definido por Vega.
- Divergencia (ejecución infinita).
- Efectos observables, como salida o interacciones que el modelo habilite.
- Llamada externa, representada condicionalmente a un contrato/hipótesis o clasificada como comportamiento no demostrado.

La relación exacta entre panic, unwind y limpieza requiere completarse antes de afirmar teoremas que incluyan esas salidas. Los backends actuales y sus limits no autorizan inferir un comportamiento matemático que no figure en la especificación.

## 5. Estado de ejecución y recursos

El estado formal crecerá por capas. Para el subconjunto propietario debe poder describir:

```text
σ = (bindings, values, owners, loans, allocations, variants, trace)
```

Los dominios abstractos deben corresponder a identidades estables: un binding/local refiere a valor disponible o movido; propietarios vivos conservan identidad; allocations registran estado/tamaño/capacidad cuando corresponda; préstamos enlazan titular y origen; variantes registran únicamente el payload activo; `trace` conserva operaciones observables y destrucciones.

Este esquema es una guía de variables matemáticas, todavía pendiente de definición formal completa. No prescribe campos nuevos en la IR ni permite representar un recurso Vega como un entero o un puntero genérico. El `DropGluePlan` y el runtime se modelarán por su contrato comprobable, distinguiendo identidad lógica, layout físico y allocator/deallocator compatible.

## 6. Semántica de ownership

### 6.1 Valores, lugares y movimientos

Un valor no-Copy vivo tiene un único propietario. Una operación move transfiere la identidad y tipo al destino y hace que la ubicación de origen quede indisponible hasta una inicialización válida. No hay uso después de move, destrucción o invalidación. Los valores Copy obedecen únicamente las reglas explícitas de Copy; duplicación propietaria exige una operación permitida, como Clone donde exista.

El estado se mantiene por proyección. Mover `x.f` cambia el estado de ese campo y no de campos hermanos disjuntos. Leer o mover el agregado completo requiere todos sus componentes disponibles. Reinicializar una proyección movida solo restaura esa proyección si el binding/operación es mutable y el layout permite el almacenamiento.

### 6.2 Préstamos y aliasing

Los préstamos compartidos admiten alias de lectura compatibles. Un préstamo mutable es exclusivo con respecto a accesos incompatibles. Todo préstamo se liga a origen, titular, tipo/modo, identidad LoanId y duración comprobada en CFG. Una vista no puede sobrevivir a su propietario ni escapar salvo reglas `from` especificadas y demostradas.

Las uniones de ramas y ciclos usan el análisis de flujo fijado por Vega. La formalización debe modelar explícitamente quizá inicializado/movido, préstamos presentes en caminos, último uso y proyecciones que el verificador ya conserva. No podrá declarar segura una unión solo porque el checker empírico actual la acepte: la meta formal deberá probar que el análisis es sólido respecto de la semántica operacional.

### 6.3 `Drop` y destrucción

Drop destruye exactamente una vez cada componente vivo con obligación de destrucción, según el plan recursivo y el orden definido por Vega. Un componente movido no se destruye desde el agregado original; un payload no activo no se accede ni destruye. Return, `?`, ramas y bucles deben producir las limpiezas normativas antes de salir. El tratamiento formal de panic/unwind, asignación fallida, construcción parcial, cancelación async y callbacks debe quedar pendiente hasta tener semántica y lowering implementados.

## 7. Estructuras, enums y tipos algebraicos

Struct se modela como producto de campos tipados con estados individuales. Enum, `Option` y `Result` se modelan como sumas con una sola variante activa y payloads tipados. La construcción inicializa campos/payloads de forma controlada; la extracción propietaria mueve el payload; match registra una prueba de variante antes de proyectarlo. Layout/padding/offsets no forman parte de la igualdad lógica del tipo, pero su correspondencia física se demuestra para cada perfil.

El soporte general de structs/enums y combinaciones de `Option[T]`/`Result[T,E]` no se infiere de esta definición: permanece acotado a los subconjuntos conectados y documentados en [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md).

## 8. Funciones, contratos, errores y terminación

Las funciones se interpretan en un entorno de firmas y contratos tipados. La semántica de una llamada define evaluación de argumentos, modo `read`/`mut`/`own`, transferencia de valor, resultado y efectos observables. Funciones externas se tratan como hipótesis explícitas; una firma no prueba la conducta de la biblioteca.

La sintaxis futura de contratos no se habilitará antes de fijar estas reglas:

- `requires P`: el caller debe probar `P` en el estado previo a llamar. La verificación del callee parte de `P`; ejecución runtime no satisface esa obligación estática.
- `ensures Q`: se prueba en toda salida normal, ligando `result` al resultado retornado y preservando el contexto de argumentos permitido. El comportamiento de errores/traps se expresa por separado cuando corresponda.
- Invariante de loop: verdadero antes de entrar, preservado por cuerpo y pasos de control, y usado para derivar la propiedad de salida.
- Invariante de estructura/colección/recurso: predicado sobre estado concreto que debe mantenerse por cada operación pública especificada.
- Terminación: requiere una variante a un orden bien fundado que decrece en todas las transiciones relevantes. Sin prueba, solo puede reclamarse corrección parcial.

La obligación se refiere a una prueba matemática aceptada por el núcleo. Parsing, typeck, tests, ejecución simbólica o resultados de IA no son certificados.

## 9. Equivalencia y preservación entre representaciones

Una transformación `T : A → B` lleva una relación `R_T` entre estados/configuraciones de A y B. Para cada paso de fuente debe demostrarse que el destino simula los efectos y resultado según el nivel elegido; y para equivalencia completa debe mostrarse también que el destino no introduce comportamientos observables ajenos. Si la representación permite stuttering o pasos internos, la relación lo especifica.

La propiedad conceptual `Sem(P) = Sem(T(P))` se interpreta como equivalencia de observaciones/trazas bajo `R_T`, no como igualdad de árboles o bytes. El teorema debe indicar dominio, tipos, operaciones, target, ABI y supuestos. Una relación de refinamiento unilateral autoriza solo una afirmación de refinamiento, no equivalencia total.

Las relaciones iniciales son pendientes para cada borde de pipeline: fuente/tokens/AST; frontend/IR; Verified IR/Resource SSA; Resource SSA/low-level; y low-level/backend. Una prueba de backend no compensa una frontend-to-IR todavía confiada. Para el ejecutable se deberá conectar también la semántica de C/ASM/toolchain, runtime, ABI, CPU y sistema operativo.

## 10. Estado de formalización

| Área | Regla normativa de Vega | Formalización mecanizada hoy |
|---|---|---|
| Sintaxis, parser y resolución | La fijan la gramática y especificación vigentes. | Pendiente. |
| Juicios de tipo y llamadas | Contratos de Vega, firmas completas y rechazo de desconocidos. | Pendiente. |
| Operacional escalar | Enteros checked, resultados/errores y efectos de Vega. | Pendiente. |
| Ownership/moves/borrows | Propietario único, LoanId, flujo y vistas con procedencia. | Pendiente como prueba matemática; hay verificadores de implementación y tests. |
| Struct/enum/Option/Result/Drop | Estado por proyección/variante, Drop recursivo según alcance implementado. | Pendiente como prueba matemática. |
| Resource SSA y low-level | Identidades, contratos, CFG, layouts y operaciones ligadas. | Pendiente como prueba de preservación. |
| Backends C/ASM/Rust | Subconjuntos y rutas actuales descritos en documentos backend/ABI. | Pendiente; diferencias de pruebas no son demostraciones. |
| Runtime, FFI y toolchains | Límites de confianza definidos en certificación/FFI. | Hipótesis explícitas/pendiente según componente. |

VFV avanzará por dependencias y no elevará un renglón a “demostrado” por tener documentación. El roadmap fija gates verificables para cada ascenso.
