# Colecciones y estructuras de datos de Vega

## Propósito y estado

Este documento registra el catálogo objetivo de colecciones, contenedores, estructuras de datos, estructuras numéricas multidimensionales y APIs de dominio solicitadas para Vega. Es un roadmap de diseño; **no declara que los nombres estén implementados ni que formen parte de la biblioteca estándar v0**. Para cada capacidad se aplica la escala común del repositorio: **especificada**, **reconocida por frontend**, **representada y verificada en IR/Resource SSA**, **implementada en backend/runtime** (con target y subconjunto explícitos) y **certificada** mediante pruebas positivas/negativas, diferenciales cuando correspondan y CI observado.

La semántica común sigue siendo la del frontend y la IR verificada de Vega. Ninguna colección puede reconstruir ownership por su cuenta ni tener reglas distintas entre C y ASM. Las operaciones deben representar explícitamente asignaciones, elementos, movimientos, préstamos, cambios de capacidad, invalidación de vistas y destrucción.

Los nombres actuales aprobados se conservan: `List[T]`, `Map[K,V]`, `Set[T]`, `SortedMap[K,V]`, `SortedSet[T]` y `Deque[T]`. No se renombran automáticamente a `Vec`, `HashMap`, `BTreeMap` o `VecDeque`. Esos nombres se registran como referencias conceptuales/posibles alias futuros, sujetos a decisión de API.

## Contrato funcional detallado

Las operaciones, firmas propuestas, reglas de préstamos/iteradores, restricciones de claves y elementos, combinaciones genéricas y hallazgos de coherencia entre typeck/checker y la API están centralizados en [contratos_tipos.md](contratos_tipos.md). Las tablas de este documento son un catálogo de diseño; no declaran que las APIs estén implementadas.

## 1. Colecciones secuenciales

| Tipo | Semántica prevista | Consideraciones |
|---|---|---|
| `List[T]` | Secuencia dinámica indexada; colección secuencial general ya prevista. | Debe definir capacidad, longitud, crecimiento, indexación, inserción, eliminación e iteración. |
| `Vector[T]` | Nombre conceptual explícito para vector dinámico contiguo. | Evaluar como alias/API alternativa de List; no introducir duplicidad semántica. |
| `Deque[T]` | Cola doble con inserción/eliminación eficiente en ambos extremos. | Definir layout circular o segmentado, crecimiento e invalidación de vistas. |
| `RingBuffer[T]` | Buffer circular de capacidad fija o configurable. | Definir política al llenarse: error, rechazo, overwrite o bloqueo; nunca implícita. |
| `Stack[T]` | Contenedor LIFO. | Definir push/pop/peek y errores de vacío mediante Option/Result. |
| `Queue[T]` | Contenedor FIFO. | Definir enqueue/dequeue/peek y política de capacidad. |
| `LinkedList[T]` | Lista enlazada. | No forma parte de la biblioteca estándar inicial aprobada; se mantiene como tipo futuro de biblioteca por sus costes de asignación/localidad. |

`Vec[T]` y `VecDeque[T]` son nombres del ecosistema Rust que sirven como referencias conceptuales; no son sintaxis Vega aprobada. La decisión actual mantiene `List[T]` y `Deque[T]`.

### 1.1 Estado real de List[T]

El frontend reconoce una superficie parcial de `List[T]`: `len`, `is_empty`, `push`, `pop`, `get`, `contains`, `clear` y `clone`. La firma de `get(Int)` devuelve `Option[T]`, pero no existe todavía un contrato genérico de vista prestada ni una cota Clone que resuelva correctamente los elementos propietarios. Por tanto, no se debe presentar `get` como un préstamo ni afirmar soporte para cualquier T.

C Resource SSA admite `List[Int]`; ASM usa listas auxiliares en la ruta Map y solo permite indexar `List[Int]`. Las operaciones de iteración, capacidad, reserva y vistas siguen siendo propuestas hasta que tengan lowering y pruebas de extremo a extremo.

## 2. Mapas, conjuntos y contenedores asociativos

| Tipo | Semántica prevista |
|---|---|
| `Map[K,V]` | Mapa hash sin orden garantizado; nombre actual aprobado. |
| `HashMap[K,V]` | Nombre conceptual/posible alias de Map, no un tipo distinto hasta decidirlo. |
| `SortedMap[K,V]` | Mapa ordenado según comparador/orden total explícito. |
| `BTreeMap[K,V]` | Referencia conceptual a mapa ordenado basado en árbol B; no renombra SortedMap. |
| `Set[T]` | Conjunto hash sin orden garantizado; nombre actual aprobado. |
| `HashSet[T]` | Nombre conceptual/posible alias de Set. |
| `SortedSet[T]` | Conjunto ordenado con orden definido. |
| `BTreeSet[T]` | Referencia conceptual a conjunto ordenado basado en árbol B. |
| `MultiMap[K,V]` | Mapa que permite múltiples valores por clave. |
| `MultiSet[T]` | Conjunto que conserva multiplicidad/frecuencia de elementos. |

Los mapas hash requieren contratos para Hash y Eq coherentes, semilla/aleatorización, colisiones, rehash y estabilidad de iteración. Los contenedores ordenados requieren un orden total consistente. No se permite que claves mutables cambien su hash/orden mientras están almacenadas, salvo una API que retire y reinserte de forma segura.

### 2.1 Contrato funcional de Map[K,V]

**Estado:** implementación conectada a Resource SSA y a los backends C/ASM para especializaciones concretas; no es soporte universal de `Map[K,V]`. La API y sus límites exactos están descritos en [contratos_tipos.md](contratos_tipos.md), sección 6.2. Esta sección resume el comportamiento observado para evitar que el catálogo proponga una semántica distinta de la construida por los agentes.

#### API actualmente tipada

| Operación | Resultado actual | Efecto |
|---|---|---|
| `len()` | Typeck actual: `Int`; objetivo v0: `UIntPtr` | Longitud de entradas vivas; la firma actual no coincide con el contrato normativo de longitudes. |
| `is_empty()` | `Bool` | Comprueba si está vacío. |
| `insert(key, value)` | `Unit` | Receptor `mut`; consume `own K` y `own V`; inserta o reemplaza. |
| `get(key)` | `Option[V]` | Lectura que devuelve copia/clon propietario del valor; no devuelve préstamo. |
| `contains_key(key)` | `Bool` | Lectura sin consumir la clave de consulta. |
| `remove(key)` | `Option[V]` | Receptor `mut`; mueve el valor fuera y destruye la clave almacenada. |
| `keys()` | `List[K]` | Devuelve lista propietaria clonando las claves. |
| `values()` | `List[V]` | Devuelve lista propietaria clonando los valores. |
| `clear()` | `Unit` | Destruye entradas vivas y libera almacenamiento interno. |
| `clone()` | El frontend infiere `Map[K,V]` | El checker reconoce el método, pero Resource SSA todavía no representa `MapClone`; no se considera disponible en los backends. |

El reemplazo no devuelve el valor anterior: conserva la clave canónica, destruye la clave entrante equivalente, retira la identidad y destruye el valor anterior, y luego instala el valor nuevo. `remove` sí transfiere el valor al `Option` resultado. Estas diferencias son normativas para la API implementada y no deben sustituirse por firmas propuestas distintas.

#### Restricciones y soporte concreto

- Claves admitidas por los backends Resource SSA: `Int` y `String`, con hashing e igualdad implementados y verificados. Las claves restantes se rechazan explícitamente.
- Valores admitidos: `Int`, `Bool`, `String` y especializaciones recursivas admitidas de `List`/`Map`.
- C tiene pruebas ejecutables para `Map[String, Int]`, `Map[String, String]`, `Map[Int, List[Int]]` y `Map[Int, Map[Int, String]]`, además de los casos escalares.
- ASM tiene pruebas diferenciales para `Map[Int, Int]`, `Map[Int, String]`, `Map[Int, Bool]`, `Map[String, List[Int]]` y `Map[Int, Map[Int, String]]`. Las listas auxiliares proyectadas pueden obtenerse y destruirse; la indexación de esas proyecciones se limita a `List[Int]`.
- Las pruebas verifican inserción/actualización, búsqueda, `contains_key`, proyecciones, longitud, eliminación, `clear`, transferencias `own`, valores anidados y destrucción. No demuestran todas las combinaciones genéricas posibles.
- Las operaciones `get`, `keys`, `values` y `clone` producen valores propietarios mediante clonación. El sistema de tipos debe incorporar cotas explícitas de clonación antes de ampliar este comportamiento a tipos arbitrarios.
- El runtime utiliza semilla de hash, direccionamiento abierto, colisiones y rehash. Los resultados de proyección conservan el orden de inserción en las rutas probadas, pero el contrato general de Map no promete orden estable.
- Los fallos de asignación del runtime actual no se exponen como `Result`; la superficie `try_reserve`/`try_insert` permanece futura y no debe presentarse como API disponible.

#### Fuera de la API implementada

No se deben presentar como disponibles `clone` en los backends de producción, `get_mut`, `remove_entry`, `get_cloned`, `keys_cloned`, `values_cloned`, `iter`, `iter_mut`, `into_iter`, `capacity`, `reserve`, `try_reserve`, `try_insert` ni `shrink_to_fit`. Requieren contratos específicos de préstamos, clonación, transferencia, fallos y/o invalidación antes de incorporarse.

### 2.2 Contrato funcional de SortedMap, Set y SortedSet

- `SortedMap[K,V]` exige `K: Ord`; igualdad según `Ord` debe ser coherente con `Eq`. Iteración siempre ordenada. Búsqueda/inserción/eliminación objetivo O(log n) en estructura balanceada.
- `Set[T]` exige `T: Hash + Eq`; inserción duplicada no aumenta longitud. Operaciones propuestas: insert, contains, remove, clear, len, is_empty, try_reserve, iter e into_iter.
- `SortedSet[T]` exige `T: Ord`; unicidad e iteración según orden total.
- Operaciones algebraicas propuestas para Set y SortedSet: union, intersection, difference y symmetric_difference. Debe fijarse para cada una si produce una colección nueva o modifica el receptor, y qué límites de Clone/ownership requiere.
- No asumir que HashSet/TreeSet son tipos Vega distintos: los nombres canónicos siguen siendo Set y SortedSet.


### 2.3 Contrato de iteración y combinaciones

Las variantes hash/ordenadas deben ofrecer una API coherente: `len`, `is_empty`, `contains`, `insert`, `remove`, `clear`, `iter`, `into_iter`; capacidad/reserva solo cuando el almacenamiento sea dinámico. Los iteradores de lectura prestan; los iteradores que consumen mueven. No se copian claves/elementos propietarios implícitamente.

Combinaciones previstas (sujetas a las cotas ya definidas):

- `Map[String, List[Int]]`, `Map[String, Map[String, Int]]`.
- `Map[UserId, User]` si UserId cumple Hash+Eq estables.
- `Set[Tuple[Int, Int]]` si todos los componentes cumplen Hash+Eq.
- `SortedMap[Int, String]`, `SortedSet[Char]` si cumplen Ord.
- `MultiMap[K,V]` conserva múltiples V por K; debe definir si remove elimina uno o todos, orden de valores e iteración.
- `MultiSet[T]` conserva multiplicidad; debe definir count, insert, remove-one, remove-all y cómo se representa la frecuencia.

### 2.4 Contenedores secuenciales adicionales

Estos nombres son propuestas de biblioteca, no tipos v0 habilitados:

| Tipo | Operaciones mínimas por especificar |
|---|---|
| `RingBuffer[T]` | push/pop en extremos, front/back, len/capacity, full/empty; política explícita al llenarse (error, reject, overwrite o bloqueo). |
| `Stack[T]` | push, pop, peek, len, is_empty, clear; pop/peek vacío devuelven Option. |
| `Queue[T]` | enqueue, dequeue, peek/front, len, is_empty, clear y política de capacidad. |
| `LinkedList[T]` | push/pop front/back, insert/remove por cursor/handle, iteración; sigue fuera de la stdlib inicial. |
| `Vector[T]` | no duplicar semántica de List; solo alias si se aprueba. |

La política de overflow de capacidad nunca puede ser implícita. Las operaciones que reservan memoria deben tener contrato de error, y los nodos/elementos propietarios deben destruirse exactamente una vez.

## 3. Colas de prioridad, índices y estructuras especializadas

- `BinaryHeap[T]` / `PriorityQueue[T]`: cola de prioridad con comparador explícito; definir min/max-heap, estabilidad (si se ofrece), actualización y eliminación.
- `Trie[K,V]`: estructura de prefijos para claves/secuencias; definir codificación de claves y propiedad de nodos.
- `LruCache[K,V]`: caché con política least-recently-used; definir capacidad, expulsión y Drop de entradas.
- `IntervalTree[T]`: consultas de intervalos; definir extremos abiertos/cerrados y orden.
- `DisjointSet[T]` / `UnionFind[T]`: estructura de conjuntos disjuntos con reglas de identidad de elementos.
- Índices hash especializados y tablas compactas podrán ser módulos de biblioteca, no tipos primitivos del lenguaje.

## 4. Árboles y grafos

Familias previstas para bibliotecas de estructuras de datos:

- Árboles generales, árboles binarios, árboles de búsqueda balanceados, heaps y tries.
- Grafos dirigidos/no dirigidos, ponderados/no ponderados, con listas de adyacencia o matrices de adyacencia.
- Nodos con identificadores/handles estables cuando las referencias directas puedan invalidarse por movimiento o reallocation.
- Algoritmos de recorrido, búsqueda, caminos, componentes y orden topológico como APIs/algoritmos, no necesariamente tipos del lenguaje.

Los nodos, aristas y referencias internas deben respetar ownership. No permitir punteros/referencias colgantes por ciclos de estructuras. Las referencias entre nodos pueden usar índices/handles validados o un tipo de propiedad compartida explícita cuando corresponda; no se introduce `Rc`/`Arc` ni ciclos de referencia silenciosos. El Drop de estructuras recursivas debe evitar desbordamiento de pila o documentar y comprobar sus límites.

## 5. Arreglos, matrices y tensores

| Tipo | Semántica prevista |
|---|---|
| `Array[T,N]` | Arreglo de longitud fija ya previsto. |
| `VectorN[T]` | Vector matemático de dimensión N; distinguirlo de un vector dinámico. |
| `Matrix[T]` | Matriz bidimensional con dimensiones y layout definidos. |
| `Tensor[T,N]` | Tensor de N dimensiones. |
| `NDArray[T,N]` | Arreglo multidimensional genérico; evaluar si es alias de Tensor o abstracción distinta. |
| `SparseMatrix[T]` | Matriz dispersa con formato explícito. |
| `SparseTensor[T,N]` | Tensor disperso con formato explícito. |

Los metadatos y operaciones deben cubrir:

- `shape`: dimensiones y validación del producto de dimensiones sin overflow.
- `strides`: desplazamientos por dimensión, unidades y comprobación de rangos.
- Layout contiguo y no contiguo, orden de ejes y representación (por ejemplo row-major/column-major).
- Slicing, sub-vistas y vistas sin copia, con préstamos ligados al buffer propietario.
- Transpose, reshape y contiguous, con condiciones explícitas para operaciones que requieren copia.
- Broadcasting con reglas de compatibilidad de dimensiones inequívocas.
- Indexación N-dimensional y validación de límites.
- Formatos sparse como CSR/CSC/COO, con invariantes de índices, offsets, orden y duplicados.
- Operaciones numéricas y kernels como biblioteca/runtime; no implican soporte automático de GPU ni de autodiferenciación.

Una vista no posee el buffer y no puede sobrevivir a su propietario. Reallocation, reshape que cambie almacenamiento o mutación estructural deben invalidar/actualizar vistas de manera comprobada. La IR debe registrar las relaciones de préstamo.

## 6. Texto Unicode y estructuras de texto

- `String` sigue siendo propietario de bytes UTF-8 y responsable de su destrucción.
- `str` sigue siendo una vista prestada; no se convierte en propietario por conveniencia.
- `Char` representa un escalar Unicode válido, no un byte ni necesariamente un grafema.
- Las APIs de texto deben distinguir bytes, puntos de código, escalares, grafemas y unidades UTF-16.
- Definir validación UTF-8, conversión UTF-16, normalización Unicode, segmentación de grafemas, búsqueda, comparación y case mapping.
- `Rope` puede ofrecer edición/concatenación eficiente de texto grande; su estructura de nodos y vistas requiere ownership y Drop explícitos.
- Las vistas por rango deben especificar si sus offsets cuentan bytes, escalares o grafemas. No mezclar unidades.

Las tablas de normalización/segmentación deben fijar versión Unicode para resultados reproducibles. No afirmar que una operación de texto es Unicode-aware si solo procesa bytes UTF-8.

## 7. Literales e inferencia de colecciones

El diseño de sintaxis puede contemplar:

- Literales de listas/secuencias, mapas/diccionarios, conjuntos y tuplas.
- Literales de arreglos/matrices/tensores con dimensiones verificables.
- Literales de números complejos y fracciones cuando se defina una gramática inequívoca.
- Literales vacíos con tipo inferido por contexto o anotación explícita.

La gramática debe distinguir mapa de conjunto (por ejemplo, por la presencia de pares clave/valor), resolver el tipo de colecciones vacías y rechazar inferencias ambiguas. No introducir sintaxis nueva solo porque una colección exista en la biblioteca. Los literales deben producir valores cuyos elementos se integren al modelo de propiedad, movimientos y Drop.

## 8. Autodiferenciación y backpropagation

Vega no debe impedir el desarrollo de autodiferenciación ni backpropagation. Estas capacidades se consideran una familia de biblioteca/runtime y no un efecto automático de declarar tipos numéricos.

Tipos/APIs posibles:

- `Variable[T]` para valores diferenciables.
- `Gradient[T]` para gradientes.
- `AutodiffContext` para el contexto de cálculo.
- `ComputationGraph` para el grafo de operaciones.
- Diferenciación forward-mode y reverse-mode.
- Backpropagation, acumulación de gradientes y gradientes dispersos.
- Operaciones diferenciables para tipos Float y, cuando se especifique, Complex.
- Interoperabilidad futura con tensores, matrices y kernels.

Debe definirse el ciclo de vida del grafo, retención/liberación de nodos, buffers intermedios, política de acumulación, orden de evaluación, operaciones no diferenciables, derivadas en límites y liberación tras backward. El grafo no puede crear ciclos de ownership ni retener buffers indefinidamente. Los tipos/operaciones no diferenciables deben producir diagnósticos explícitos o requerir una API que los trate como constantes.

## 9. Requisitos transversales de implementación y certificación

Toda colección/estructura debe cumplir lo siguiente antes de considerarse soportada:

1. **Contrato de API:** operaciones, complejidad esperada, orden, errores, invalidación de iteradores/vistas y garantías de estabilidad documentadas.
2. **Identidad:** cada buffer, nodo, elemento propietario y asignación tiene identidad rastreable; los IDs dinámicos no se sustituyen por índices ficticios.
3. **Ownership:** insert, replace, remove, pop, clone, move, resize, reallocation, iteración y destrucción conservan propiedad y aliasing.
4. **Fallos:** reserva fallida e inicialización parcial dejan el contenedor en estado válido y destruyen exactamente los elementos inicializados.
5. **Drop:** cada elemento/nodo/buffer se destruye exactamente una vez, también en error, salida anticipada y destrucción anidada.
6. **Vistas:** slices, iteradores y vistas multidimensionales tienen préstamos verificables y se invalidan correctamente.
7. **IR:** Resource SSA representa operaciones reales de la estructura y transiciones de propiedad; no se reconstruyen desde AST en los backends certificados.
8. **Backends:** C y ASM consumen la misma IR verificada. El backend que no soporte una operación la rechaza antes de emitir código.
9. **Pruebas:** positivos/negativos, límites, colisiones, rehash, resize, fallos de asignación, iteradores/vistas, UTF-8 y destrucción.
10. **Diferencial:** ejecutar el mismo corpus admitido en C y ASM y comparar resultados/efectos; ASan/UBSan y TSan donde aplique.
11. **Estado:** distinguir diseño, especificación, prototipo, implementación, integración y certificación. No marcar completo por parser/typeck ni por tests aislados.

## 10. Orden de roadmap propuesto

Este roadmap amplía el catálogo sin adelantar ni reemplazar las fases actuales de PR #10. La implementación se programa después de cerrar las dependencias de propiedad/IR/Drop/backends aprobadas.

1. Escalares y anchuras fijas: Int4/UInt4, Float16/BFloat16/Float128 y reglas de overflow/redondeo.
2. Numéricos dinámicos/exactos: BigInt/BigUInt, Decimal, BigDecimal, Rational y BigRational.
3. Complejos: Complex32/64/128 y operaciones para DSP.
4. Colecciones base: consolidar List/Map/Set/SortedMap/SortedSet/Deque; definir aliases solo si se aprueban.
5. Estructuras adicionales: Stack, Queue, RingBuffer, LinkedList, PriorityQueue, heaps, tries, árboles y grafos.
6. Bits y layouts: Bit, BitArray, BitSet, BitField, PackedStruct y flags.
7. Texto Unicode avanzado: normalización, grafemas, conversiones, Rope y vistas.
8. Multidimensional/sparse: Matrix, Tensor, NDArray, shape/strides, vistas, broadcasting, CSR/CSC/COO.
9. Autodiferenciación: Variable, Gradient, contexto/grafo, forward/reverse mode y backpropagation.
10. Certificación integrada: Resource SSA, Drop, runtime, C/ASM, FFI cuando corresponda y CI.

## 11. Límites de alcance y compatibilidad con las decisiones vigentes

- Este documento no modifica la especificación v0 ni habilita por sí mismo nuevos tipos, literales, APIs o sintaxis.
- No renombra `List` a `Vec`, `Map` a `HashMap`, `SortedMap` a `BTreeMap`, ni `Deque` a `VecDeque`.
- `LinkedList` queda fuera de la biblioteca estándar inicial aprobada y se conserva como posibilidad futura de biblioteca.
- No se introducen `Rc`, `Arc`, `RefCell` o `RwLock`; se mantienen `Shared[T]`, `Weak[T]` y `Mutex[T]`.
- No se habilita `unsafe` en Vega v0.
- No se modifica la arquitectura de una semántica común verificada ni el orden de trabajo vigente de PR #10.
