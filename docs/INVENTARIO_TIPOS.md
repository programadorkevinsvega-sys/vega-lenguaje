# Inventario maestro de tipos de Vega

> **Alcance:** inventario transversal de nombres, familias, aridades y estado observado en esta rama. No habilita sintaxis ni APIs por aparecer aquí.
>
> **Autoridad:** los contratos normativos y las reglas de composición están en [contratos_tipos.md](contratos_tipos.md). La especificación general está en [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md). Este archivo indexa el catálogo completo y distingue tipos de lenguaje, tipos de biblioteca, tipos externos y representaciones internas. Si hay discrepancia, prevalece el contrato normativo; la implementación se describe con evidencia de código y backend.

La futura consulta de capacidad por tipo/backend reutilizará este catálogo junto con metadata real de compilador, lowering y runtime; este Markdown no es por sí solo evidencia de soporte. El diseño DX/AX está en [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md) y [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md).

Las reglas futuras de transferencia/compartición y ejecución paralela se documentan en [COMPUTACION_PARALELA_VEGA.md](COMPUTACION_PARALELA_VEGA.md); SIMD, GPU y layouts de dispositivo en [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md). Ni la lista de tipos ni esos diseños marcan un tipo o acelerador como disponible.

## 1. Criterio de clasificación

Cada nombre debe pertenecer a una categoría principal y puede tener roles secundarios:

- **Escalar nativo:** valor indivisible con representación y operaciones primitivas del lenguaje.
- **Tipo explícito de representación:** escalar cuyo tamaño, signo, precisión o ABI se elige expresamente.
- **Tipo de texto/vista:** texto propietario o acceso prestado a bytes/elementos.
- **Algebraico:** suma discriminada con variantes y payloads.
- **Compuesto:** producto de campos/elementos con layout y destrucción recursiva.
- **Genérico:** constructor parametrizado por tipos, constantes o metadatos.
- **Colección/estructura de biblioteca:** contenedor o estructura de datos implementada como biblioteca/runtime, no necesariamente primitiva.
- **Tipo especializado/de dominio:** abstracción numérica, científica, geométrica, temporal, gráfica o de bits.
- **Tipo externo/opaco:** identidad y ABI proceden de un módulo externo; su layout/ownership requieren contrato.
- **Tipo interno de compilador/IR:** representación que no es automáticamente un nombre utilizable en código Vega.

Estados usados en las tablas:

- **Registrado:** aparece en el catálogo de nombres del type checker.
- **Frontend parcial:** parser/typeck/checker reconocen solo parte del contrato.
- **Diseño:** aparece en la especificación o roadmap, pero no está registrado como tipo builtin o no tiene implementación.
- **Implementado acotado:** existe lowering/runtime/backend para un subconjunto concreto; se indica el target.
- **Interno:** solo existe como representación del compilador/IR, no como tipo fuente habilitado.

Para no confundir niveles, el estado por tipo se debe leer en cinco etapas separadas: contrato especificado, reconocimiento frontend, representación y verificación IR/Resource SSA, lowering ejecutable en backend/runtime y certificación por pruebas observadas. Las tablas siguientes indican el nivel alcanzado y su límite concreto; ninguna etapa implica automáticamente la siguiente.

## 2. Escalares nativos y tipos explícitos

### 2.1 Contrato aprobado para Vega

| Nombre fuente | Identidad / dominio normativo | Registro frontend actual |
|---|---|---|
| `Int` | Alias exacto de `Int64`; signed 64-bit | Registrado |
| `Int8`, `Int16`, `Int32`, `Int64` | Enteros signed de anchura fija | Registrados |
| `Int128` | Entero signed de 128 bits | No registrado |
| `UInt` | Alias exacto de `UInt64`; unsigned 64-bit | Registrado |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | Enteros unsigned de anchura fija | Registrados |
| `UInt128` | Entero unsigned de 128 bits | No registrado |
| `IntPtr`, `UIntPtr` | Enteros del tamaño del puntero del target | No registrados |
| `Float` | Alias exacto de `Float64`; IEEE-754 binary64 | Registrado |
| `Float32` | IEEE-754 binary32 | Registrado |
| `Float64` | IEEE-754 binary64 | Registrado |

Todos son escalares primitivos de aridad cero, sin propiedad dinámica ni Drop; son valores Copy. Los alias no crean identidad, layout, overloads ni traits distintos. La normalización de alias aún es una brecha del type checker.

**Semántica normativa:** enteros de precisión fija con overflow checked; división truncada hacia cero; resto con signo del dividendo; bitwise sobre N bits; shifts con conteo validado; flotantes IEEE-754 round-to-nearest, ties-to-even; sin fast-math; sin promociones ni conversiones implícitas. Las conversiones exactas fallan cuando el valor no es representable. La ficha normativa consolidada, las reglas de overflow y conversión, los vectores de prueba y los criterios de certificación están en [contratos_tipos.md](contratos_tipos.md), secciones 2.1–2.9.

**Estado real:** `require_numeric` admite únicamente `Int` y `Float`. Los demás nombres registrados no obtienen automáticamente aritmética. La ruta escalar low-level de producción genera `Unit`, `Int` y `Bool`; no genera `Float` en C ni ASM. Float y F64 existen en el modelo IR, pero carecen de lowering de producción certificado. La tabla de nombres no implica ejecución.

### 2.2 Candidatos numéricos ampliados

| Familia | Nombres inventariados | Estado |
|---|---|---|
| Enteros estrechos empaquetados | `Int4`, `UInt4` | Roadmap; definir si son tipos aritméticos o formatos de almacenamiento |
| Enteros arbitrarios | `BigInt`, `BigUInt` | Diseño especializado |
| Flotantes reducidos/ampliados | `Float16`, `BFloat16`, `Float128` | Diseño especializado |
| Decimales | `Decimal32`, `Decimal64`, `Decimal128`, `BigDecimal` | Diseño especializado |
| Racionales | `Rational`, `BigRational` | Diseño especializado |
| Complejos | `Complex32`, `Complex64`, `Complex128` | Diseño especializado |

Estos nombres necesitan contratos propios de precisión, representación, redondeo, overflow, excepciones, ABI, asignación y operaciones. No son alias automáticos de Float ni se habilitan por el nombre.

### 2.3 Tipos escalares/de dominio solicitados para ampliar el catálogo

| Nombre candidato | Decisión pendiente |
|---|---|
| `Byte` | Determinar si es alias exacto de `UInt8` o tipo nominal distinto |
| `Color` | Definir si es tipo nominal o alias de una representación como `UInt32`; fijar canales, orden, espacio de color y conversiones |
| `Pixel` | Definir si representa un canal, un píxel empaquetado o un elemento de imagen |
| `Duration` | Definir unidad interna, rango, signo, precisión y conversiones |
| `Angle` | Ya figura como tipo conceptual; fijar unidad canónica y conversión explícita |

Los nombres `i8/u8/f32/f64` se consideran candidatos de alias sintácticos para los nombres canónicos `Int8/UInt8/Float32/Float64`; no se aceptan como nombres oficiales hasta aprobar una política única de alias y diagnóstico. No se duplicará semántica entre dos grafías.

## 3. Texto y vistas

| Tipo | Aridad | Naturaleza | Estado |
|---|---:|---|---|
| `String` | 0 | Propietario de bytes UTF-8 y responsable de su liberación | Implementado acotado en C y ASM |
| `str` | 0 | Vista prestada e inmutable sobre texto UTF-8 | Frontend parcial; no es un propietario |
| `Slice[T]` | 1 | Vista prestada sobre una secuencia de T | Registrado; soporte integral pendiente |
| `Rope` | Biblioteca | Texto estructurado para edición/concatenación | Diseño |

Regla: `String` y `str` son tipos nominales distintos y no se unifican ni convierten implícitamente. El type checker ya exige identidad nominal exacta y contiene pruebas negativas en ambas direcciones. `str` permanece clasificado como descriptor duplicable en la tabla interna `COPY_NAMES` para el flujo del checker; eso no le concede el trait semántico `Copy`, no copia el buffer y no elimina el préstamo. La integración completa de la vista y su procedencia en IR/backends sigue siendo pendiente.

La ficha normativa completa (representación, UTF-8, ownership, moves, préstamos, coerción, operaciones, errores, ABI/FFI y pruebas positivas/negativas) está en [contratos_tipos.md](contratos_tipos.md), sección 3. La implementación acotada de String propietario en C/ASM no equivale a soporte integral de str ni a disponibilidad backend de todos los métodos del frontend.

Discrepancias y obligaciones pendientes: `String.len()` y `str.len()` tienen retorno normativo `UIntPtr`, pero el frontend auditado devuelve `Int` y todavía no registra `UIntPtr`. Cada vista debe conservar origen, `OwnerId`, `AllocationId`, `LoanId` y liveness en el análisis/IR; el descriptor runtime de puntero/longitud no reemplaza esa procedencia. Los joins, alias, llamadas indirectas y bucles deben preservar o rechazar procedencias no demostrables. Para las firmas String v0 que no devuelven `Result`, el contrato fija fallo fatal uniforme `StringAllocationFailure` con código 101 en C/ASM y publicación atómica; la paridad real sigue pendiente. Nada de esto se considera implementado por aparecer aquí.

## 4. Tipos algebraicos y de error

| Tipo | Aridad | Variantes/rol | Estado |
|---|---:|---|---|
| `Option[T]` | 1 | `Some(T)`, `None` | Enum builtin del frontend; backend parcial |
| `Result[T,E]` | 2 | `Ok(T)`, `Err(E)` | Enum builtin del frontend; backend parcial |
| `Enum` definido por usuario | Genéricos opcionales | Suma discriminada, variantes unitarias o con payload | AST/parser/typeck; layout/Drop y backends generales pendientes |
| `Error` | 0 | Tipo de error usado por APIs estándar | Nombre registrado; contrato de biblioteca por completar |

Solo la variante activa de un enum contiene payload vivo. `Option` y `Result` no son meros marcadores: requieren layout, construcción/extracción, match exhaustivo, propagación, movimiento y Drop del payload activo.

## 5. Tipos compuestos y agregados

| Tipo | Parámetros | Naturaleza | Estado |
|---|---|---|---|
| `Struct` definido por usuario | Genéricos opcionales | Producto de campos nombrados | AST/parser/typeck; layout/Drop parcial; codegen general pendiente |
| `Tuple[T1,...,Tn]` | Tipos posicionales | Producto de aridad fija | Diseño; no hay literal/constructor de tupla en AST |
| `Array[T,N]` | Tipo de elemento y longitud constante | Secuencia fija contigua | Diseño; no builtin ni lowering fuente integral |
| `Enum` definido por usuario | Genéricos opcionales | Suma discriminada | Frontend reconocido; backend general pendiente |

Los agregados deben preservar inicialización por campo, movimientos parciales, reinicialización, payload activo, layout/alineamiento y Drop recursivo. Una vista no puede almacenarse como campo propietario.

## 6. Constructores genéricos del núcleo

La aridad indicada es la del contrato del constructor, no el número de tipos concretos que puede contener recursivamente.

| Constructor | Aridad | Rol | Registro actual |
|---|---:|---|---|
| `List[T]` | 1 | Secuencia dinámica propietaria | Registrado; Resource SSA representa operaciones explícitas; C admite `List[Int]` y especializaciones propietarias indicadas en BACKENDS; ASM la usa en rutas auxiliares de Map y solo indexa `List[Int]` |
| `Map[K,V]` | 2 | Mapa hash propietario | Registrado; C/ASM admiten especializaciones concretas |
| `Option[T]` | 1 | Ausencia explícita | Registrado como enum |
| `Result[T,E]` | 2 | Éxito/error explícitos | Registrado como enum |
| `Shared[T]` | 1 | Propiedad compartida explícita | Registrado; runtime/backend concurrente integral pendiente |
| `Weak[T]` | 1 | Referencia débil | Registrado; runtime/backend integral pendiente |
| `Mutex[T]` | 1 | Acceso mutable sincronizado mediante guard | Registrado; runtime/backend integral pendiente |
| `Slice[T]` | 1 | Vista prestada de secuencia | Registrado; soporte integral pendiente |
| `Future[T]` | 1 | Resultado de función async | Nombre registrado por separado; polling/cancelación/Drop integral pendientes |
| `Box[T]` | 1 | Propiedad única indirecta | Diseño; no registrado como builtin |
| `Array[T,N]` | 2 | Almacenamiento fijo | Diseño; no registrado como builtin |
| `Tuple[T1,...,Tn]` | Variable | Agregado posicional | Diseño; no registrado como builtin |

### 6.1 Genéricos definidos por el usuario

El lenguaje permite parámetros genéricos en funciones, structs y enums, y cotas sobre parámetros. El frontend también reconoce traits e implementaciones.

Traits predefinidos registrados en el type checker: `Clone`, `Eq`, `Copy`, `Send`, `Json`, `Error`, `From`, `Hash` y `Ord`. El nombre `Error` también está registrado como tipo concreto de error; la especificación debe conservar una separación inequívoca entre el espacio de nombres de tipos y el de traits para que `Error` como payload y `T: Error` no se confundan.

Límites observados: no existe `impl[T]` genérico ni tipos asociados; `dyn Trait` no está implementado. La monomorfización actual especializa funciones genéricas; no se debe inferir por ello monomorfización integral de layouts de structs/enums o de todos los métodos. La comprobación de cotas en el pipeline de especialización también tiene alcance parcial.

Las propiedades `Copy`, `Clone`, `Eq`, `Hash`, `Ord` y `Send` no se heredan por contener un tipo que las tenga. Cada derivación debe satisfacer reglas estructurales verificadas.

## 7. Colecciones y estructuras de biblioteca

### 7.1 Colecciones aprobadas como nombres canónicos

| Tipo | Aridad | Semántica | Estado |
|---|---:|---|---|
| `List[T]` | 1 | Secuencia dinámica | Implementación parcial |
| `Map[K,V]` | 2 | Mapa hash | Implementación acotada C/ASM |
| `Set[T]` | 1 | Conjunto hash | Diseño |
| `SortedMap[K,V]` | 2 | Mapa ordenado | Diseño |
| `SortedSet[T]` | 1 | Conjunto ordenado | Diseño |
| `Deque[T]` | 1 | Cola doble | Diseño |

Decisión normativa: `List[T]` es la secuencia dinámica canónica. `Vector[T]` no se aprueba como alias de secuencia ni como segundo contenedor equivalente. `VectorN[T]` identifica la familia matemática; la forma `Vector[T,Dimension]` se retira como nombre canónico. `Vec`, `HashMap`, `BTreeMap`, `HashSet`, `BTreeSet` y `VecDeque` son referencias de otros ecosistemas, no nombres Vega alternativos aprobados.

### 7.2 Colecciones y estructuras futuras de biblioteca

- Secuenciales: `RingBuffer[T]`, `Stack[T]`, `Queue[T]`, `LinkedList[T]`.
- Asociativas: `MultiMap[K,V]`, `MultiSet[T]`.
- Prioridad/índices: `BinaryHeap[T]`, `PriorityQueue[T]`, índices hash especializados.
- Prefijos/caché/intervalos: `Trie[K,V]`, `LruCache[K,V]`, `IntervalTree[T]`.
- Conjuntos disjuntos: `DisjointSet[T]`, `UnionFind[T]`.
- Árboles y grafos: familias de árboles, grafos dirigidos/no dirigidos y algoritmos asociados. Los algoritmos no son necesariamente tipos.
- Texto: `Rope`.

`LinkedList[T]` queda fuera de la biblioteca estándar inicial aprobada. Estas estructuras son tipos/APIs de biblioteca propuestos, no primitivas del lenguaje ni capacidades v0 habilitadas.

## 8. Tipos especializados de bits y layout

| Tipo | Rol | Estado |
|---|---|---|
| `Bit` | Valor lógico de un bit | Diseño |
| `BitArray` | Secuencia compacta de bits | Diseño |
| `BitSet` | Conjunto compacto de bits | Diseño |
| `BitField` | Campo empaquetado | Diseño |
| `Flags` | Conjunto de flags tipados | Diseño |
| `PackedStruct` | Agregado con layout empaquetado | Diseño; requiere reglas ABI/alineamiento/endianess |

Debe definirse orden de bits, endianess, padding, alineamiento, atomicidad y acceso no alineado. `PackedStruct` no puede habilitar accesos inseguros implícitos.

## 9. Tipos científicos, dimensionales y multidimensionales

| Familia | Tipos | Estado |
|---|---|---|
| Magnitudes/unidades | `Quantity[T,Dimension]` | Diseño |
| Geometría | `Vector[T,Dimension]`, `Point[T,Dimension]`, `Angle` | Diseño |
| Vector matemático | `VectorN[T]` | Diseño |
| Matrices/tensores | `Matrix[T]`, `Tensor[T,N]`, `NDArray[T,N]` | Diseño |
| Dispersos | `SparseMatrix[T]`, `SparseTensor[T,N]` | Diseño |

`Dimension` debe ser metadato de compilación verificable; las operaciones geométricas y dimensionales requieren reglas explícitas. Los tensores requieren shape, strides, layout, límites, vistas y contratos de alias/copia. Ninguno implica automáticamente SIMD, GPU, kernels ni autodiferenciación.

**Colisión resuelta:** `List[T]` es la secuencia dinámica; `Vector[T]` queda sin aprobar; `VectorN[T]` nombra el vector matemático de dimensión N. La forma `Vector[T,Dimension]` se retira como nombre canónico para no reutilizar una misma raíz con semánticas distintas.

## 10. Tipos/APIs de autodiferenciación

| Nombre | Rol | Estado |
|---|---|---|
| `Variable[T]` | Valor rastreado/diferenciable | Diseño |
| `Gradient[T]` | Gradiente asociado al tipo/shape | Diseño |
| `AutodiffContext` | Sesión y política de acumulación | Diseño |
| `ComputationGraph` | Grafo y buffers intermedios | Diseño |

Son abstracciones de biblioteca/runtime. No se infiere autodiff por utilizar Float, Complex, Matrix o Tensor.

## 11. Tipos funcionales y de ejecución asíncrona

| Forma | Naturaleza | Estado |
|---|---|---|
| Firma `fn(T1,...,Tn) -> R` | Tipo funcional interno de inferencia/IR | Representación interna; no hay constructor de tipo fuente general |
| Función declarada `fn` | Callable con firma, parámetros, retorno y genéricos | Frontend reconocido |
| Lambda/closure | Expresión callable con parámetros y cuerpo | Nodo AST presente; captura, layout y codegen integral no habilitados |
| `Future[T]` | Resultado de `async fn` | Nombre registrado y retorno frontend; poll/waker, pinning/estabilidad, cancelación y Drop integral pendientes |

La existencia de `Expr::Lambda`, `Type::Fn` o `Type::Function` no significa que Vega tenga closures de primera clase plenamente soportadas ni que exista una sintaxis de anotación para tipos de función. Los backends C/ASM rechazan closures y async fuera de los subconjuntos expresamente documentados.

## 12. Tipos externos y de APIs estándar

| Nombre/forma | Naturaleza | Estado |
|---|---|---|
| `Listener` | Handle de red opaco | Nombre registrado en typeck |
| `Conn` | Handle de conexión opaco | Nombre registrado en typeck |
| `Request` | Struct de petición con campos String | Struct registrado en typeck |
| `db.Conn`, `http.*` y nombres cualificados | Tipos importados/externos | Opacos o dinámicos si no existe contrato |
| Tipos declarados en `extern` | Tipos C/Rust opacos o con campos declarados | Dependen del ABI, manifiesto y contrato externo |

`Error`, `Listener`, `Conn`, `Request` y `Future` se registran aparte de la lista `BUILTIN_TYPES`. No deben omitirse del inventario solo por no pertenecer a esa constante.

Los tipos opacos no se almacenan por valor, no se consideran `Send` y no reciben layout/Drop inferidos sin contrato verificable. C ABI v2 y Rust nativo tienen alcances distintos; C++ sigue siendo diseño.

## 13. Tipos internos del compilador: no son API fuente

| Representación | Módulo | Significado |
|---|---|---|
| `Type::Con(name,args)` | typeck | Constructor nominal/genérico del frontend |
| `Type::Fn(params,result)` | typeck | Firma funcional interna |
| `Type::Var(id)` | typeck | Variable de inferencia |
| `Type::Never` | typeck | Flujo divergente interno |
| `Type::Dyn` | typeck | Placeholder de tipo externo/no resuelto; no equivale a `dyn Trait` |
| `Type::Unit/Bool/I64/F64/String` | Verified IR | Tipos físicos directos de la IR |
| `Type::Resource(name)` | Verified IR | Recurso propietario opaco en la IR |
| `Type::Vega{head,args,ownership}` | Verified IR | Tipo Vega resuelto con clasificación de ownership |
| `Type::Function` | Verified IR | Firma funcional en IR |
| `Type::Unknown(name)` | Verified IR | Tipo no resuelto |
| `Type::AnyRead` | Verified IR | Argumento polimórfico permitido solo en modo read |
| `Type::Ref` | Verified IR | Referencia/préstamo interno con clase de borrow |
| `LayoutType::Parameter` | Verified IR | Parámetro simbólico de layout genérico |
| `LayoutType::View` | Verified IR | Vista no propietaria en layout |
| `ValueOwnership` | Verified IR | Clasificación Copy, Owned, View o Unknown |

No exponer estos nombres internos como tipos del lenguaje sin una decisión normativa y una sintaxis/API deliberadas.

## 14. Literales y construcciones de tipo observadas

El lexer/AST actual produce literales `Int(i64)`, `Float(f64)`, `Str(String)` y `Bool(bool)`. No existe literal fuente de `Char`, Byte, complejos, racionales, decimales, bits, Color, Pixel, Array o Tuple. El AST sí tiene expresiones de lista y mapa; no tiene literales de conjunto ni de tupla/arreglo.

Las declaraciones fuente admiten `struct`, `enum`, `trait`, `impl`, parámetros genéricos y referencias de tipo con argumentos. `TypeRef` representa los argumentos genéricos como otros `TypeRef`; no existe todavía una representación general de argumentos constantes como `N = 4` ni de metadatos dimensionales de compilación. La presencia de una forma en AST no garantiza lowering o codegen.

## 15. Hallazgos que deben resolverse para cerrar el inventario

1. **Registro vs. especificación:** añadir al type checker, cuando corresponda, `Int128`, `UInt128`, `IntPtr`, `UIntPtr` y demás tipos aprobados; no incorporarlos antes de definir sus operaciones y representación.
2. **Semántica numérica:** ampliar `require_numeric` y operaciones solo tras fijar conversiones, overflow, redondeo y paridad de backend.
3. **String/str:** la equivalencia semántica se eliminó del type checker. Quedan pendientes: retorno `UIntPtr` de `len()` (hoy typeck devuelve `Int` y `UIntPtr` no está registrado), coerción contextual comprobada, procedencia `OwnerId`/`AllocationId`/`LoanId`, liveness path-sensitive y por punto fijo en bucles, y certificación de la vista en cada backend. También falta hacer observable y uniforme entre C/ASM el fallo fatal de asignación `StringAllocationFailure` (código 101) y su limpieza atómica. `COPY_NAMES` solo expresa clasificación interna del descriptor, no el trait `Copy`.
4. **Never:** decidir si y cuándo puede anotarse en firmas fuente; mantener su rol de flujo divergente incluso si no se expone.
5. **Genéricos:** completar obligaciones de traits y monomorfización de funciones, métodos, layouts y Drop; no aceptar combinaciones por analogía.
6. **Agregados:** Tuple/Array necesitan sintaxis, typeck, layout, lowering, movimientos parciales y Drop.
7. **Colecciones:** Set/SortedMap/SortedSet/Deque y contenedores futuros necesitan contratos antes de registrarse.
8. **Box:** decidir API de construcción fallible, acceso, consumo y Drop antes de añadirlo a BUILTIN_TYPES.
9. **Vector:** colisión resuelta: `List[T]` secuencia dinámica; `VectorN[T]` vector matemático; `Vector[T]` no aprobado.
10. **Dominio/alias:** decisiones base fijadas: `Byte` será alias de `UInt8`; `Color` y `Pixel` serán nominales; `i8/u8/...` quedan como posibles alias no habilitados. Faltan fichas operativas y soporte.
11. **Tipos funcionales:** fijar si las funciones/closures son valores de primera clase, cómo se tipan sus capturas y qué representa `Future[T]` en runtime.
12. **Constantes genéricas:** definir sintaxis y representación de longitudes/shape/dimensiones constantes antes de habilitar `Array[T,N]` y tipos multidimensionales.
11. **FFI:** inventariar tipos por ABI y target; un nombre opaco no implica layout ni seguridad.
12. **API/implementación:** mantener matrices separadas para reconocimiento, IR/Resource SSA, runtime, C, ASM y certificación. Para el detalle vigente por operación, consultar `BACKENDS_C_ASM.md`; los logs de tareas y auditorías antiguas son evidencia histórica, no estado actual.

## 16. Fuentes de verdad auditadas

- `src/typeck.rs`: `BUILTIN_TYPES`, `COPY_NAMES`, `STD_TRAITS`, tipos registrados adicionales, `builtin_method`, `require_numeric`.
- `src/ast.rs`: TypeRef, parámetros genéricos, Struct, Enum, Trait, Impl, literales y expresiones.
- `src/verified_ir.rs`: Type, ValueOwnership, LayoutType y layouts fuente.
- `src/resource_ir.rs`: recursos, String, List, Map, operaciones e identidades dinámicas.
- `src/monomorphize.rs`: especialización actual de funciones genéricas.
- `docs/ESPECIFICACION_V0.md`: decisiones normativas generales.
- `docs/contratos_tipos.md`: semántica y composición por tipo.
- `docs/tipos.md`: catálogo y roadmap de implementación.
- `docs/coleciones_estructuras.md`: estructuras de datos y roadmap de biblioteca.
- `docs/BACKENDS_C_ASM.md`: subconjuntos ejecutables de C y ASM.

**Regla final:** el inventario solo se considera cerrado cuando cada nombre tiene categoría, aridad, semántica, restricciones, naturaleza de propiedad, operaciones, estado por etapa y decisión explícita de inclusión/exclusión en v0. Ningún nombre de roadmap se convierte en API habilitada por aparecer en esta lista.

## 17. Decisiones normativas y pendientes reconocidos

Las decisiones de nombres no se confunden con la implementación:

| Tema | Decisión vigente | Pendiente real |
|---|---|---|
| `String` / `str` | Tipos distintos: `String` propietario UTF-8; `str` vista prestada inmutable. El type checker ya no los unifica. `len()` normativamente devuelve `UIntPtr` en bytes UTF-8. | Typeck devuelve hoy `Int`; `UIntPtr` no está registrado. Faltan coerción contextual, procedencia `OwnerId`/`AllocationId`/`LoanId`, liveness en CFG/IR, representación/certificación integral de `str` y paridad C/ASM del fallo de asignación fatal código 101. |
| Numéricos | Nombres canónicos fijados; `Int=i64`, `UInt=u64`, `Float=f64`; anchuras explícitas conservan identidad propia. | Solo `Int` y `Float` pasan hoy `require_numeric`. Faltan reglas por tipo/operador para overflow, división, resto, bitwise, shifts, conversiones, redondeo y paridad C/ASM. |
| `Vector` | `List[T]` es secuencia dinámica; `VectorN[T]` es vector matemático; `Vector[T]` no se aprueba. | Diseñar e implementar `VectorN` y metadatos dimensionales; no reutilizar `Vector` con aridades distintas. |
| `Array[T,N]` | Agregado contiguo de longitud constante, dos argumentos de distinta clase: tipo `T` y constante `N`. | AST/typeck solo modelan argumentos de tipo; faltan const generics, evaluación constante, layout, inicialización, movimientos y Drop. |
| Nominalidad/alias | `Byte = UInt8` como alias; `Color` y `Pixel` nominales; abreviaturas `i8/u8/f32/f64` no habilitadas. | Definir formato, operaciones, conversiones, ABI y pruebas de Color/Pixel; aprobar explícitamente cualquier alias sintáctico futuro. |

El descriptor `str` figura en la clasificación interna `COPY_NAMES` porque esa tabla alimenta `VarKind` del flujo de ownership. No debe interpretarse como implementación del trait fuente `Copy`: duplicar el descriptor no duplica ni libera el buffer y el préstamo debe seguir vivo hasta su último uso. La auditoría de loans debe verificar esta separación.

El catálogo numérico es un inventario de nombres, no un permiso para operar con todos. No se habilita una operación hasta definir sus dominios, resultado, errores, overflow/redondeo y representación común para cada backend.

---

## 18. Estado consolidado de las ocho familias documentales

La autoridad normativa de las reglas comunes y de cada familia está en [contratos_tipos.md](contratos_tipos.md), secciones 1–13. Este inventario registra alcance y deuda sin convertir diseño en implementación.

| Familia | Tipos incluidos | Cierre documental y brecha que permanece | Estado de implementación |
|---|---|---|---|
| Algebraicos | Option, Result, Struct, Enum | Contrato de tags, payload activo, inicialización parcial, movimientos, match, propagación, layout y Drop fijado. Falta completar decisiones/firmas de APIs no aprobadas y certificar cada combinación. | Frontend parcial/reconocido; IR, layout, Drop y backends no son universales. |
| Agregados y vistas | Array[T,N], Tuple, Slice[T], Range | Reglas de N=0, overflow de layout, inicialización por elemento, movimientos parciales, límites y procedencia de vistas fijadas. Sintaxis/constructores y lowering siguen siendo gates. | Array/Tuple no tienen soporte fuente integral; Slice/Range no deben confundirse con tipos propietarios. |
| Colecciones | List, Map, Set, SortedMap, SortedSet, Deque y futuras estructuras | Propiedad, Hash/Eq/Ord, colisiones, duplicados, orden, iteradores, invalidación, fallos y semántica no-Copy fijados. Las APIs adicionales deben especificarse antes de habilitarse. | Map y List tienen especializaciones parciales; no hay soporte genérico universal. |
| Propiedad y concurrencia | Box, Shared, Weak, Mutex, Future | Identidad, transferencia, conteos, guards, cancelación, suspensión y Drop definidos como requisitos normativos. Faltan contratos operativos completos y evidencia por backend. | Reconocimiento/implementación parcial según tipo; no inferir concurrencia ni async completos. |
| Nominales y dominio | Byte, Char, Unit, Never, Color, Pixel, Duration, Angle, IDs | Distinción alias/nominal, invariantes, conversiones, traits, layout y ABI fijados. Cada tipo de dominio aún requiere rango/unidad y API aprobados. | Catálogo/roadmap; no implica tipos fuente implementados. |
| Numéricos avanzados | BigInt/BigUInt, Float16/BFloat16/Float128, Decimal, Rational, Complex, bits y packed | Precisión, formatos, redondeo, límites, división por cero, comparación y layout binario especificados como requisitos. Faltan decisiones de formato exacto donde se marca pendiente y vectores certificados. | Mayoritariamente planificados; no asumir runtime o backend. |
| Científicos y multidimensionales | Quantity, Point, VectorN, Angle, Matrix, Tensor, NDArray, sparse | Dimensiones SI, operaciones geométricas, shape/strides, broadcasting, vistas y formatos sparse definidos. Faltan firmas/API y representación exacta por target. | Planificados; Tensor no implica GPU, SIMD ni autodiff. |
| Funcionales y asíncronos | Funciones como valores, closures, Future, generadores, streams | Capturas, escape, transferencia, suspensión, cancelación, errores y Drop definidos como obligaciones. Falta completar modelo de ejecución y pruebas de cada transición. | No declarar async/generadores completos por la existencia de firmas o tipos registrados. |

### 18.1 Estados que no deben confundirse

- **Diseño catalogado:** el nombre y propósito aparecen en este inventario.
- **Contrato documental:** están fijados dominio, invariantes, operaciones, errores, propiedad y composición.
- **Frontend reconocido:** parser/typeck/checker aceptan y validan la construcción concreta.
- **IR verificada:** lowering conserva identidad, movimientos, préstamos, layout y Drop y el verificador lo comprueba.
- **Backend/runtime:** existe generación y ejecución real para un target/ABI y una especialización identificados.
- **Certificado:** positivos, negativos, pruebas de seguridad y CI pasan en el commit indicado.

Un estado superior requiere evidencia de todos los niveles anteriores. La ausencia de evidencia se registra como pendiente, no como soporte implícito.

### 18.2 Pendientes que siguen abiertos por decisión, no por omisión

1. La firma de lectura de elementos no-Copy en List y Map: elegir Clone explícito o vista ligada al contenedor; no emitir copias propietarias implícitas.
2. La API de iteradores e invalidación para cada colección.
3. El conjunto exacto de constructores/literales y la sintaxis fuente de Array, Tuple, Slice y Range.
4. Los formatos exactos de Float128, Decimal y representación física de tipos empaquetados por target.
5. La política pública de errores de asignación para cada API fallible y su equivalencia C/ASM.
6. Los traits y límites de transferencia/compartición para Shared, Mutex, Future y closures.
7. La API y las reglas de precisión de Quantity, Matrix, Tensor, autodiff y kernels.
8. La política de ABI/versionado para tipos nominales exportados y agregados con layout público.

Estos pendientes son explícitos y bloquean la habilitación de las capacidades afectadas. No autorizan a debilitar la especificación ni a modificar el orden técnico del PR.

### 18.3 Informe de auditoría de consistencia

La comparación familia por familia entre el inventario, contratos, AST/parser, typeck/checker, IR, layouts/Drop, Resource SSA, backends y fixtures está registrada en [AUDITORIA_CONSISTENCIA_TIPOS.md](AUDITORIA_CONSISTENCIA_TIPOS.md). Ese informe es diagnóstico, no una fuente normativa nueva: identifica brechas y contradicciones que deben reconciliarse con los contratos de las secciones 1–13 y con el estado real del código. No declara soporte ni certificación adicional.
