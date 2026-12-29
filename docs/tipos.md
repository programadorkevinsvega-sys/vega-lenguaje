Roadmap maestro de implementación completa de tipos en Vega

La futura experiencia DX/AX consultará las firmas, ownership, restricciones y estado backend descritos aquí junto a los metadatos efectivos del compilador; no tratará este roadmap como API implementada. Véanse [EXPERIENCIA_DESARROLLADOR_AGENTES.md](EXPERIENCIA_DESARROLLADOR_AGENTES.md) y [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md).
Objetivo: que todos los tipos incorporados de Vega estén completamente soportados por Resource SSA, backend C y backend ASM, manteniendo una sola semántica, propiedad segura y destrucción determinista.

## Contratos funcionales completos

El inventario transversal de nombres, familias, aridades y estado observado está en [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md). La especificación funcional por tipo —operaciones, firmas propuestas, restricciones genéricas, ownership, errores, combinaciones permitidas/prohibidas y pendientes de coherencia con el compilador— está centralizada en [contratos_tipos.md](contratos_tipos.md). Este catálogo y su roadmap no declaran implementación ni certificación. En todo el repositorio se usa la misma escala de estado: **especificado** (contrato normativo definido), **reconocido por frontend** (lexer/parser/typeck/checker), **representado y verificado en IR/Resource SSA**, **implementado en backend/runtime** (indicando target y subconjunto concretos) y **certificado** (pruebas positivas, negativas, diferenciales cuando correspondan y CI observado). Un estado posterior no se presume a partir de uno anterior.

## Modelo de tipos aprobado y reglas de diseño

### Dos niveles de utilización de tipos

Vega ofrece tipos habituales para escribir la mayoría de los programas con una API sencilla y tipos explícitos para los casos que requieren control preciso de representación, memoria, interoperabilidad o concurrencia. Esta distinción describe la experiencia de uso; no establece una proporción obligatoria de código ni implica que todos los tipos estén ya implementados.

**Tipos habituales:** `Int`, `UInt`, `Float`, `Bool`, `Char`, `String`, `str`, `List[T]`, `Map[K, V]`, `Set[T]`, `Option[T]` y `Result[T, E]`. `Int`, `UInt` y `Float` tienen las representaciones fijas definidas en esta sección. `String` es propietario y `str` es una vista prestada; no son nombres intercambiables.

**Tipos explícitos:** `Int8`…`Int128`, `UInt8`…`UInt128`, `IntPtr`, `UIntPtr`, `Float32`, `Float64`, `Box[T]`, `Shared[T]`, `Weak[T]` y `Mutex[T]`. Se utilizan cuando el programa necesita anchuras exactas, interoperabilidad ABI, almacenamiento indirecto, propiedad compartida explícita o sincronización.

Vega adopta como fundamento los principios de propiedad única, movimientos, préstamos compartidos y mutables, vidas útiles y destrucción determinista del modelo de Rust. Estos fundamentos no se presentan como una invención exclusiva de Vega. Vega define su propia especificación de tipos, conversiones, contratos, inferencia, análisis de flujo y límites de implementación sobre esos principios; no afirma equivalencia completa con el compilador de Rust ni que este sea el único modelo posible de seguridad de memoria. El análisis estático aplica las reglas de Vega, incluyendo duración/último uso y flujo de control. Sus diferencias previstas son la experiencia de escritura de alto nivel, la inferencia permitida por sus reglas, los contratos explícitos para fronteras nativas/FFI y una semántica común verificada para C y ASM. Son objetivos de diseño y no se declaran implementados sin integración y certificación de extremo a extremo. El compilador puede inferir tipos locales y analiza/verifica las reglas de propiedad, movimientos y préstamos. Esa inferencia no introduce silenciosamente `Box`, compartición, conteo de referencias, locks ni asignaciones que cambien la semántica, el coste observable, la identidad, la destrucción o el ABI. `Box[T]` se expresa explícitamente; compartir requiere `Shared[T]`/`Weak[T]`; el acceso sincronizado requiere `Mutex[T]`.

Vega no adopta automáticamente tipos ni semánticas de otros lenguajes por similitud de nombres. En particular, `Rc`, `Arc`, `RefCell` y `RwLock` no forman parte del conjunto aprobado por esta especificación. `Unit` y `Never` son tipos especiales con funciones distintas, documentados junto a los tipos primitivos.

La presencia de un tipo en esta clasificación significa que forma parte del diseño del lenguaje, no que esté soportado en todos los backends. Su soporte solo se declara completo cuando está integrado en typeck, layout, Verified IR/Resource SSA, ownership, Drop, backend y certificación según corresponda.

Este apartado fija la dirección del lenguaje; no adelanta fases de implementación ni declara soporte completo. La especificación normativa es [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md).

### Tipos numéricos predeterminados y exactos

- `Int` es siempre entero con signo de 64 bits; `UInt` es siempre entero sin signo de 64 bits.
- `Float` es siempre binary64; `Float32` es binary32 y `Float64` es el nombre explícito de binary64.
- Se ofrecen `Int8/16/32/64/128` y `UInt8/16/32/64/128` para anchuras explícitas.
- `IntPtr` y `UIntPtr` siguen la anchura del puntero del target y se reservan para tamaños/offsets/plataforma/ABI; no se usan para formatos binarios portables.
- `Bool`, `Char` (escalar Unicode válido), `Unit` y `Never` son tipos distintos. `Never` representa una expresión que no produce un valor ni retorna normalmente; debe ser compatible con el análisis de flujo y no confundirse con `Unit`.
- No hay conversiones numéricas implícitas peligrosas. En v0, `as` no forma parte de la gramática; las conversiones potencialmente fallidas deberán usar una operación comprobada como `.try_into()?`. Los backends comparten idéntica semántica.

### Estado real de Option, Result y tipos algebraicos

- Typeck registra Option[T] como `Some(T)`/`None` y Result[T,E] como `Ok(T)`/`Err(E)`. Comprueba `match` exhaustivo para enums conocidos y Bool.
- `?` sobre Result comprueba el tipo de error de retorno y exige `From` cuando difiere; `?` sobre Option exige retorno Option. `unwrap` está clasificado como consumo por ownership.
- El runtime/backend no debe inferirse desde el frontend: C Resource SSA implementa rutas acotadas de Option y `String.to_int() -> Result[Int, Error]`, incluida propagación compatible con `?`; esto no habilita Result genérico. ASM tampoco ofrece Result general.
- Struct/Enum son reconocidos por AST/parser/typeck y existen layouts/planes Drop parciales. Los backends de producción todavía no admiten codegen general de Struct/Enum desde Resource SSA.
- `Never` es interno al type checker; no se acepta aún como tipo builtin de usuario. La exhaustividad y el flujo divergente se comprueban en frontend, pero su soporte backend depende del pipeline verificado.

### Estado real de escalares y sintaxis numérica

La semántica normativa completa de los escalares numéricos está en [contratos_tipos.md](contratos_tipos.md), secciones 2.1–2.9. Incluye identidad y aliases, rangos, layout, overflow checked, división/resto, bitwise, shifts, IEEE-754, conversiones exactas, literales, composición y matriz de certificación.

- Identidad normativa: `Int = Int64`, `UInt = UInt64`, `Float = Float64`. Son aliases exactos, no tipos con semánticas independientes. La normalización de estos aliases aún no está completa en typeck.
- Enteros: overflow produce `Overflow`; división por cero produce `DivisionByZero`; shifts inválidos producen `InvalidShift`. No hay wrapping, saturación ni promoción implícitos.
- Flotantes: binary32/binary64 IEEE-754, round-to-nearest ties-to-even; sin fast-math. `%`, bitwise y shifts no están definidos para Float.
- Conversiones: explícitas y exactas por defecto; los valores no representables producen `ConversionError`. No hay cast `as` ni API numérica general certificada.
- Lexer: enteros decimales convertidos a `i64`; flotantes decimales convertidos a `f64`; no hay sufijos, prefijos hex/bin/oct ni notación científica.
- AST/parser: no existe nodo de cast `as`, operadores bitwise ni shifts; los literales solo son Int, Float, String y Bool.
- Typeck: `require_numeric` acepta solo `Int` y `Float`. UInt, enteros explícitos y Float32/Float64 están registrados, pero no reciben la aritmética correspondiente. Int128/UInt128/IntPtr/UIntPtr no están registrados.
- Backend: Verified scalar IR modela overflow checked para Int add/sub/mul/negate; ASM de producción lo verifica. El emisor C low-level de producción, igual que el ASM, admite solo el subset escalar `Unit`/`Int`/`Bool`; no implementa la matriz completa de escalares. Verified scalar IR aún no define división/resto. ASM de producción rechaza Float; no hay paridad numérica C/ASM certificada.

Estas limitaciones son discrepancias de implementación respecto del contrato, no alternativas semánticas permitidas. No ampliar operadores ni tipos aceptados antes de completar lowering común, runtime, C, ASM y pruebas de la matriz normativa.

### Texto, colecciones y tipos compuestos

- El literal `"Hola"` es la forma directa de escribir texto; al materializarse como valor `String` tiene propiedad del buffer y destrucción propia. En un contexto prestado puede exponerse como `str` sin transferir propiedad.
- `String("Hola")` no es un constructor especial ni una conversión implícita definida por Vega. No se fija `String::from`/`String::new` como API del lenguaje hasta definir e implementar explícitamente sus firmas en la biblioteca estándar.
- `String` es propietario e inmutable por defecto; `str` es una vista prestada e inmutable, sin propiedad ni destrucción del buffer.
- `Array[T, N]` es un arreglo de longitud fija conocida en el tipo; `Slice[T]` es una vista prestada sobre una secuencia y nunca posee sus elementos.
- `Tuple[T1, ...]` agrupa una cantidad fija y ordenada de valores, con layout y movimientos por campo.
- `List[T]`, `Map[K,V]`, `Set[T]`, `SortedMap[K,V]`, `SortedSet[T]` y `Deque[T]` son las colecciones previstas. No se incluye `LinkedList` en la biblioteca estándar inicial.
- `Future[T]` es el tipo de resultado de `async fn`; su representación, polling, cancelación y destrucción deben quedar definidos antes de certificar async.
- `Option[T]` y `Result[T,E]` representan ausencia y error explícitos.
- La implementación de cada tipo exige typeck, representación/layout, lowering/IR, ownership y Drop cuando corresponda, soporte real de backend y pruebas positivas/negativas. Un nombre registrado no equivale a soporte de extremo a extremo.

### Propiedad, memoria y concurrencia

- Se conserva el modelo Vega: un propietario por valor no-`Copy`, movimientos para transferir, `.clone()` explícito para duplicar y vistas prestadas con reglas de lifetimes.
- `Box[T]` representa propiedad única indirecta; cualquier elección física optimizada debe preservar semántica, identidad, destrucción y ABI.
- `Shared[T]`/`Weak[T]` son explícitos. No se infiere conteo de referencias ni se crea sharing silencioso al asignar un valor movido.
- `Mutex[T]` ofrece mutabilidad sincronizada con guards verificados. No se importan automáticamente `Cell`, `RefCell` o `RwLock` como semánticas de Rust.
- La concurrencia debe respetar transferencia segura, aliasing, exclusividad y ausencia de data races.

### APIs estándar y FFI

Las APIs usan tipos que reflejan su dominio: longitudes/capacidades/índices con `UIntPtr`; tamaños de archivo con el tipo definido por el contrato (habitualmente `UInt64`); códigos de protocolo con anchura explícita; `Int` para contadores generales cuando corresponda. FFI resuelve tipos C como `c_long` según target/ABI concreto, nunca mediante una suposición universal. Ninguna conveniencia de API puede debilitar los contratos de ownership o seguridad.

### Operaciones inseguras y FFI

- Vega v0 no ofrece `unsafe` en el código fuente. El rechazo conservador y el análisis común de tipos, ownership, préstamos, vidas útiles, aliasing, layout y Drop siguen siendo obligatorios.
- `extern`, los manifiestos y los contratos describen obligaciones de interoperabilidad; no prueban que una biblioteca externa las cumpla.
- No usar `trusted` ni `extern_verified` como anotaciones que conviertan una implementación externa en segura/verificada por declaración.
- Un posible `unsafe` futuro deberá ser explícito y limitado a operaciones enumeradas, con obligaciones para validez de punteros, alineamiento, aliasing, duración, inicialización, asignadores, concurrencia y destrucción. Los wrappers seguros deberán encapsular y probar esas obligaciones.
- Esta nota documenta criterios futuros; no habilita sintaxis ni adelanta la fase de implementación v0.

### Inventario de implementación observado en esta rama

Esta tabla separa reconocimiento del frontend de soporte de extremo a extremo. Los nombres registrados en typeck no equivalen a una implementación física en los dos backends.

| Familia | Frontend/typeck | Resource SSA y runtime | Backend C | Backend ASM | Estado que debe comunicarse |
|---|---|---|---|---|---|
| `Int`, `Bool`, `Unit` | Reconocidos | SSA escalar low-level verificada | Subconjunto escalar de producción | Subconjunto escalar nativo | Implementación acotada; no representa todos los escalares |
| `Float`, `Float32`, `Float64` | Nombres reconocidos | F64 está modelado en IR; sin lowering de producción | C lo rechaza | ASM lo rechaza | Reconocidos/modelados parcialmente; no implementados en backend |
| Enteros de anchura fija | Typeck enumera hasta 64 bits; 128 bits y punteros no están en su catálogo builtin actual | Sin lowering integral completo | No certificado integralmente | Rechazados fuera del subconjunto escalar | Parcial/roadmap |
| `String` / `str` | Tipados; ownership distingue propietario/vista | Resource SSA con identidad y transferencias para String raíz | String directo desde Resource SSA | String nativo desde Resource SSA | Subconjunto String completado según tarea; no equivale a soporte de agregados |
| `List[T]` | Firma builtin parcial (`push`, `pop`, `get`, `contains`, `len`, `clear`, `clone`) | Operaciones Resource explícitas; identidad dinámica | `List[Int]`, `List[String]` y algunas listas de struct con layout; operaciones varían por especialización | Listas auxiliares de Map; indexación solo `List[Int]` | No es una colección genérica completa; ver operaciones exactas en BACKENDS |
| `Map[K,V]` | Firmas builtin enumeradas | Operaciones explícitas, incluido `MapClone`, y verificador de identidades clave/valor | Especializaciones recursivas documentadas; incluye clone | Especializaciones recursivas documentadas; no incluye clone | Implementación acotada y distinta por backend; T7 de Fase 6 parcial |
| `Option[T]`, `Result[T,E]` | Variantes, match, unwrap y propagación presentes | Integración parcial; Option para resultados de Map | Option acotado para Map; no general | Rechazados por ruta escalar | Parcial |
| `Struct`, `Enum` | AST/parser/typeck reconocen declaraciones y genéricos | Layout y Drop parciales; no hay integración general de propietarios compuestos | Resource SSA C rechaza declaraciones Struct/Enum | ASM los rechaza en la ruta actual | Frontend parcial; backends pendientes |
| `Tuple`, `Array[T,N]` | No están en el AST como literales ni en `BUILTIN_TYPES` como tipos builtin | Sin lowering/layout integral desde fuente | Sin soporte integral | Sin soporte integral | Roadmap; no disponibles en v0 actual |
| `Shared[T]`, `Weak[T]`, `Mutex[T]`, `Slice[T]`, `Future[T]` | Algunos nombres están registrados; async produce Future | No hay runtime/IR integral para todos | No certificado | No certificado; async y vistas rechazados | Diseño y soporte parcial de frontend |
| `Box[T]`, `Set[T]`, `SortedMap[K,V]`, `SortedSet[T]`, `Deque[T]` | No forman parte del catálogo builtin actual completo | Sin implementación integral | Sin soporte integral | Sin soporte integral | Roadmap; no declarar disponibles |

Fuentes de estado: `src/typeck.rs`, `src/checker.rs`, `src/resource_ir.rs`, `src/resource_c_codegen.rs`, `src/asm_string_codegen.rs`, `docs/BACKENDS_C_ASM.md` y las tareas `odd/tasks/phase1-string-completion.md` / `odd/tasks/phase-6-map.md`. Las limitaciones por especialización y las pruebas ejecutables prevalecen sobre cualquier descripción general de una familia.

### Estado de implementación

Este modelo es una decisión de diseño y un objetivo de implementación. Las fases siguientes del roadmap siguen siendo obligatorias: tipos escalares, agregados, genéricos, Option/Result, colecciones, vistas, memoria compartida y certificación. No declarar una familia terminada hasta que funcione en Resource SSA, C y ASM con pruebas de ejecución y rechazo.

Este roadmap conserva la arquitectura aprobada:
Frontend común

Lexer · Parser · Typeck · Ownership · Loans · Lifetimes


Verified Vega IR + Resource SSA

Tipos · ValueId · OwnerId · AllocationId · CFG · Move · Borrow · Drop


Backend C

Runtime C · GCC / Clang


Backend ASM

Runtime nativo · x86-64 SysV




Los backends deben consumir las mismas decisiones semánticas verificadas. No se permite reconstruir ownership desde AST, recurrir a C desde ASM ni crear semánticas independientes.



Fase 1. String propietario y vistas str

**String propietario: implementación acotada registrada como completada** en odd/tasks/phase1-string-completion.md (commits d350615 y 18b34d0). El registro documenta ejecución diferencial C/ASM, transferencias, reasignaciones, retornos y fallo de asignación. El backend C de producción consume Resource SSA; ASM usa su emisor nativo String sobre Resource SSA. Esto no declara soporte de todos los métodos reconocidos por typeck ni certificación global de la Fase 1.1.

**Pendiente: completar la semántica de vistas str y certificar la frontera String/str.** El contrato normativo queda fijado en [contratos_tipos.md](contratos_tipos.md), sección 3.8; esta ficha no declara implementadas sus obligaciones.

- `String.len()` y `str.len()` deben devolver `UIntPtr`, con longitud en bytes UTF-8. El type checker auditado todavía devuelve `Int` y `UIntPtr` aún no está registrado: es una discrepancia abierta, no una conversión implícita ni una capacidad disponible.
- Implementar y verificar coerción contextual `String -> str` como préstamo read, sin copia ni transferencia de propiedad. Cada vista debe conservar procedencia enlazada a origen, `OwnerId`, `AllocationId` y `LoanId` en el análisis/IR.
- Resolver liveness por último uso en todos los caminos, alias, re-préstamos, llamadas directas/indirectas, joins path-sensitive y bucles hasta punto fijo. Rechazar cualquier vista cuyo origen, duración o exclusividad no pueda demostrarse.
- Rechazar vistas que escapen del origen, sobrevivan a move/drop/reasignación, se almacenen en agregados propietarios o crucen await/hilos sin contrato aprobado.
- Bloquear mutación, realocación y liberación mientras existan préstamos incompatibles.
- Precisar el descriptor físico de vista y su ABI interna sin convertir el registro privado actual de ASM en ABI pública. El descriptor runtime (puntero/longitud) no sustituye la procedencia estática.
- Validar UTF-8 en las fronteras de bytes externos y comprobar límites UTF-8 para operaciones por offset.
- Política normativa de asignación: las operaciones String v0 con firmas que no devuelven Result terminan con fallo fatal uniforme `StringAllocationFailure` (código 101 en C y ASM); no publican resultados parciales y limpian temporales. La paridad real de diagnóstico, código de salida y limpieza entre backends sigue pendiente de implementación/certificación. APIs recuperables futuras deberán declarar Result explícitamente.
- Separar métodos reconocidos por frontend de métodos realmente bajados por cada backend; rechazar operaciones sin lowering.
- Certificar moves, préstamos, retornos, ramas, bucles, temporales, UTF-8, longitud UIntPtr, errores, fallos forzados de asignación y destrucción exactamente una vez mediante pruebas positivas/negativas diferenciales, ASan/UBSan y contabilidad de memoria.

Criterio de salida de esta parte pendiente: String propietario y str prestado comparten una semántica verificada; ninguna vista queda colgante y ningún backend inventa ownership. La implementación acotada actual de String no certifica str ni todos los métodos reconocidos por el frontend.
Fase 2. Completar todos los tipos escalares
Tipos: Int (i64 fijo), UInt (u64 fijo), Int8, Int16, Int32, Int64, Int128, UInt8, UInt16, UInt32, UInt64, UInt128, IntPtr, UIntPtr, Float (binary64), Float32, Float64, Bool, Char, Unit y Never.

Actualmente el subconjunto común de los backends no cubre todos estos tipos.
Resource SSA
- Ampliar los tipos físicos de la IR.
- Preservar anchura, signo, precisión y alineamiento.
- Definir explícitamente operaciones aritméticas y comparaciones.
- Representar conversiones con reglas verificables.
- Incorporar políticas de overflow.
Backend C
- Representación mediante los tipos enteros de anchura fija.
- Operaciones de punto flotante.
- Conversiones seguras.
- Comparaciones y operaciones de caracteres.
Backend ASM
- Instrucciones enteras para las anchuras correspondientes.
- Operaciones SSE para Float32 y Float64.
- ABI de argumentos y retornos.
- Conversiones y comparaciones.
- Control de overflow.
Char debe representar un valor Unicode válido, no confundirse con un byte UTF-8.

Criterio de salida: cada tipo escalar tiene representación, operaciones, conversiones y ejecución equivalente en C y ASM.

Fase 3. Tipos agregados: Struct, Enum, Tuple y Array
Tipos: estructuras y enumeraciones, tuplas y arreglos de longitud fija, incluidos agregados con campos o elementos propietarios.

Esta fase es fundamental para que los tipos genéricos y los resultados puedan destruirse correctamente.
Resource SSA
- Layout físico verificado.
- Proyecciones de campos con identidad propia.
- Identidad de padres y propietarios.
- Movimiento parcial de campos.
- Reinicialización individual.
- Estados de variantes.
- Construcción y extracción de payloads.
- Drop recursivo.
Backend C
- Estructuras y uniones físicas.
- Movimiento de estructuras.
- Destrucción recursiva de campos.
- Destrucción específica de variantes.
- Gestión de campos parcialmente movidos.
Tuple y Array
- Layout contiguo verificado, tamaño y alineación.
- Acceso por índice/posición con límites comprobados cuando corresponda.
- Movimiento parcial de campos de tuplas y elementos de arreglos solo donde el modelo de inicialización pueda representarlo.
- Drop recursivo de elementos inicializados, incluidos arreglos parcialmente inicializados.
Backend ASM
- Layout físico conforme al ABI.
- Acceso a campos, índices, tuplas y variantes.
- Movimiento de valores compuestos.
- Drop glue nativo.
- Paso de valores compuestos entre funciones.
Criterio de salida: structs y enums propietarios funcionan sin doble liberación, pérdida de campos ni destrucción incompleta.

Fase 4. Genéricos y monomorfización completa
Dependencia de las fases posteriores
Los genéricos no pueden quedar solamente en el verificador de tipos.
Resource SSA
- Especializar T con tipos concretos.
- Conservar identidad de la instancia monomorfizada.
- Resolver layouts genéricos.
- Especializar operaciones de movimiento y destrucción.
- Verificar constraints antes de generar código.
Traits
- Resolver implementaciones concretas.
- Aplicar cotas como T: Copy, T: Send y traits definidos por el usuario.
- Especializar métodos.
- Preservar firmas y modos read, mut y own.
Backends
C y ASM deben recibir las mismas instancias concretas y generar las mismas operaciones semánticas.

Criterio de salida: no existen genéricos que funcionen en typeck pero fallen durante lowering o generación de código por falta de especialización.

Fase 5. Option y Result completos
Tipos: Option[T] y Result[T,E].

Estos tipos deben integrarse sobre el sistema de Enum de la fase 3 y la monomorfización de la fase 4.
Implementar
- Some, None, Ok y Err.
- Construcción y extracción de valores.
- is_some, is_none, is_ok, is_err.
- unwrap con sus condiciones verificadas.
- match exhaustivo.
- Movimiento de payloads.
- Destrucción del payload activo.
- Propagación ?.
- Conversión de errores mediante From.
Criterio de salida: Option y Result funcionan con valores escalares y propietarios, incluyendo String, structs, enums y colecciones. La destrucción del payload debe ser exactamente una vez.

Fase 6. Colecciones dinámicas
Tipos del roadmap: `List[T]`, `Map[K,V]`, `Set[T]`, `SortedMap[K,V]`, `SortedSet[T]` y `Deque[T]`.

**Map tiene una implementación sustancial conectada a Resource SSA y a C/ASM**, registrada en `odd/tasks/phase-6-map.md`. Los trabajos T2–T6 figuran completados para el subconjunto documentado; T7 permanece parcial por la suite global y sus límites explícitos. Esto no cierra Fase 6: las demás familias de colecciones siguen siendo trabajo pendiente, y Map tampoco admite cualquier combinación genérica. Ver [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md) y [contratos_tipos.md](contratos_tipos.md) para los subconjuntos y firmas exactas.
List
- Asignación dinámica.
- Capacidad y longitud.
- Indexación con comprobación de límites.
- push, insert, remove, pop.
- clear y truncate.
- Iteración.
- Movimiento de elementos.
- Reasignación.
- Destrucción individual de cada elemento.
Map
- Asignación dinámica.
- Insertar, buscar, actualizar y eliminar.
- Validación de claves.
- contains_key, keys, values.
- clear.
- Identidad independiente de claves y valores.
- Destrucción recursiva de entradas.
Set
- Inserción, búsqueda, eliminación y contains.
- Unicidad según la semántica de Eq/Hash.
- Destrucción de cada elemento exactamente una vez.
SortedMap y SortedSet
- Orden total definido por el contrato de comparación.
- Inserción, búsqueda, iteración ordenada y eliminación.
- Layout/runtime y destrucción de nodos o almacenamiento interno.
Deque[T]
- push_front, push_back, pop_front, pop_back, acceso e iteración.
- Crecimiento, wrap-around y destrucción de elementos.
Resource SSA
Cada elemento debe tener identidad verificable, estado de inicialización y propietario. La reasignación y la eliminación deben generar las transiciones correctas.
Backends
Ambos deberán tener runtime y generación nativa, sin reconstruir la semántica desde AST. Las colecciones ordenadas y no ordenadas deben conservar su contrato de orden, igualdad y hash en ambos backends.

Criterio de salida: colecciones escalares, propietarias, anidadas y genéricas funcionan con destrucción comprobada de cada elemento.

Fase 7. Vistas y préstamos completos
Tipos: str y Slice[T].

Una vista nunca debe convertirse accidentalmente en propietario.
Implementar
- Representación física de vistas.
- Dirección, longitud y límites.
- Relación con el propietario original.
- LoanId y origen del préstamo.
- Duración del préstamo.
- Liberación al último uso.
- Préstamos en ramas y bucles.
- Parámetros read y mut.
- Retornos con from.
- Restricciones de almacenamiento y escape.
Para str, la vista no libera memoria. Para Slice[T], tampoco puede convertirse en una colección propietaria.

Criterio de salida: ningún backend puede generar código que permita que una vista sobreviva a su propietario o que viole las reglas de aliasing.

Fase 8. Indirección, propiedad compartida y concurrencia
Tipos: Box[T], Shared[T], Weak[T] y Mutex[T].

Es la fase que completa los fundamentos de gestión de memoria compartida y concurrencia.
Box[T]
- Almacenamiento indirecto con propietario único.
- Asignación, acceso, movimiento y liberación.
- Drop del contenido exactamente una vez.
- Contrato de asignación fallida y alineación.
Shared[T]
- Conteo de referencias.
- Clonación incrementando referencias.
- Destrucción decrementando referencias.
- Liberación final exactamente una vez.
- Referencias compartidas entre funciones y estructuras.
- Atomicidad cuando exista acceso entre hilos.
Weak[T]
- Referencias débiles.
- Contador independiente.
- Operación de actualización a Option[Shared[T]].
- Liberación de referencias débiles.
- Prevención de accesos a objetos destruidos.
Mutex[T]
- Primitivas de bloqueo y desbloqueo.
- Acceso mutable exclusivo.
- Guards con duración verificable.
- Liberación automática ante salidas anticipadas.
- Comportamiento definido frente a fallos y unwind.
Concurrencia
- Garantías de Send.
- Seguridad de aliasing.
- Sin carreras de datos.
- Sin desbloqueos perdidos.
- Sin referencias inválidas entre hilos.
Criterio de salida: pruebas de ejecución concurrente con TSan, pruebas de destrucción y comprobaciones negativas de operaciones inseguras.

Fase 9. Integración y certificación global
Esta fase no consiste en añadir más tipos: consiste en demostrar que todos los anteriores funcionan juntos.

Se deben construir pruebas combinadas como:
- List[String].
- Map[String, List[Int]].
- Option[String].
- Result[List[User], Error].
- Box[String].
- Shared[List[String]].
- Set[String], SortedMap[Int, String], SortedSet[Int] y Deque[String].
- Array[String, 4] y tuplas con campos propietarios.
- Future[Result[String, Error]] con cancelación y destrucción verificadas.
- Mutex[Map[Int, String]].
- Structs que contienen Option, Result y colecciones.
- Enums con payloads propietarios.
- Funciones genéricas que reciben y devuelven recursos mediante own.
- Vistas str y Slice[T] con préstamos entre funciones.
Certificación obligatoria
Validación	Condición
Resource SSA	IR canónica verificada
OwnerId	Identidad conservada
AllocationId	Asignaciones rastreables
Drop	Exactamente una vez
C	Ejecución real
ASM	Ejecución real
Diferencial	Resultados equivalentes
ASan / UBSan	Sin errores
TSan	Sin carreras
Negativos	Operaciones inseguras rechazadas
CI quality	Verde


Resumen de fases y dependencias
Secuencia de implementación
1. Fase 1 — String y propiedad

   Cerrar PR #10 y propiedad nativa en C/ASM.
2. Fase 2 — Escalares

   Anchuras enteras y sin signo (incluidos UInt e Int128/UInt128), flotantes, Bool, Char, Unit y Never.
3. Fase 3 — Agregados

   Struct, Enum, Tuple y Array; layouts, movimientos parciales y Drop recursivo.
4. Fase 4 — Genéricos y Traits

   Monomorfización real en la IR y los backends.
5. Fase 5 — Option y Result

   Payloads, match, From y propagación ?.
6. Fase 6 — Colecciones dinámicas

   List, Map, Set, SortedMap, SortedSet y Deque; elementos dinámicos y destrucción individual.
7. Fase 7 — str y Slice

   Préstamos y duración de vistas.
8. Fase 8 — Box, Shared, Weak y Mutex

   Indirección, referencias compartidas y concurrencia segura.
9. Fase 9 — Certificación integral

   Paridad y garantías de extremo a extremo.

Reglas para aceptar cada fase
No se debe avanzar por el simple hecho de que el código compile.

Cada fase debe cumplir estas condiciones:
1. Resource SSA contiene las operaciones necesarias y su verificador valida las transiciones.
2. C y ASM consumen las operaciones verificadas, no semántica reconstruida.
3. El runtime ejecuta correctamente las operaciones y gestiona la memoria.
4. Existen pruebas positivas y negativas del compilador y del programa ejecutado.
5. La destrucción se comprueba por identidad de propietario, no solamente con un contador global.
6. CI quality termina correctamente, con las suites ejecutadas en paralelo cuando sean independientes.
Además, ASM mantendrá inicialmente el perfil x86-64 Linux/System V. Tener layouts para otra arquitectura no significará que ese backend ya esté implementado en ella.
Resultado final que buscamos
Objetivo de arquitectura
Una sola semántica para todos los tipos de Vega:
- El frontend determina qué operaciones son válidas.
- Resource SSA registra qué debe suceder.
- El verificador garantiza que las operaciones sean consistentes.
- C ejecuta esas operaciones mediante su runtime.
- ASM ejecuta esas mismas operaciones mediante instrucciones nativas.
Ningún tipo se considerará terminado hasta funcionar en los tres niveles: Resource SSA, C y ASM.

## Ampliación del catálogo numérico y de tipos especializados

Esta ampliación registra las familias solicitadas para el diseño y roadmap de Vega. **No cambia los tipos ya aprobados, no los renombra y no declara que estén implementados.** Cada entrada queda planificada hasta completar typeck, layout, Verified IR/Resource SSA, ownership, Drop, runtime, backends C/ASM y certificación. Los nombres en PascalCase son los nombres canónicos de documentación; las formas abreviadas de estilo C/Rust se consideran posibles alias sintácticos y no se habilitan sin decisión e implementación explícitas.

### Enteros de anchura fija y enteros arbitrarios

| Tipo | Semántica prevista | Estado de diseño |
|---|---|---|
| `Int4` / `UInt4` | Enteros de 4 bits con y sin signo; el almacenamiento puede empaquetarse, pero el layout y acceso deben especificar cómo se representan. | Planificado; requiere reglas de empaquetado. |
| `Int8`…`Int128` / `UInt8`…`UInt128` | Enteros de anchura fija, incluidos los de 128 bits. | Ya forman parte del catálogo aprobado; soporte integral se verifica por target/backend. |
| `BigInt` / `BigUInt` | Enteros de precisión arbitraria con y sin signo; el tamaño crece según el valor y la memoria disponible. | Planificado como tipo de biblioteca/runtime, no primitivo de tamaño fijo. |

Los nombres `i4`, `u4`, `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, `u64`, `i128` y `u128` pueden evaluarse como alias de los nombres canónicos, pero no sustituyen la nomenclatura actual ni implican sintaxis soportada. Para todos los enteros debe especificarse el comportamiento de overflow: comprobado, saturado, wrapping o fallible, seleccionado de forma explícita y consistente. No se permite overflow silencioso indefinido ni que C y ASM difieran.

### Tipos de punto flotante

| Tipo | Semántica prevista |
|---|---|
| `Float16` | IEEE-754 binary16, con reglas de conversión y redondeo definidas. |
| `BFloat16` | Formato bfloat16, distinto de IEEE binary16. |
| `Float32` | IEEE-754 binary32. |
| `Float64` | IEEE-754 binary64; `Float` conserva su equivalencia aprobada con binary64. |
| `Float128` | Formato de 128 bits cuya representación y conformidad IEEE deben fijarse antes de implementarlo. |

Un target sin instrucciones nativas puede usar lowering/software runtime solo si conserva exactamente la semántica especificada. No se debe asumir que Float16, BFloat16 o Float128 tienen soporte nativo en todos los targets. Las conversiones fijan redondeo, subnormales, NaN, infinitos, excepciones y pérdida de precisión.

### Aritmética exacta, decimal y compleja

- `Decimal32`, `Decimal64` y `Decimal128`: decimales de precisión/representación fija. Deben definir codificación, escala, precisión, redondeo, overflow, división y operaciones admitidas.
- `BigDecimal`: decimal de precisión arbitraria, con escala y política de redondeo explícitas.
- `Rational` y `BigRational`: fracciones exactas; la variante arbitraria no limita numerador/denominador a una anchura fija. Deben definirse normalización, signo, denominador cero y crecimiento de memoria.
- `Complex32`, `Complex64` y `Complex128`: números complejos compuestos por componentes reales de precisión definida. Deben especificar layout, operaciones, comparación (no asumir orden total), conversiones y funciones matemáticas. Son relevantes para procesamiento de señales, DSP y cálculo científico.

Estos tipos numéricos compuestos pueden depender de la biblioteca estándar/runtime; no deben presentarse como escalares primitivos si su representación es agregada o dinámica.

### Bits, campos empaquetados y representación binaria

- `Bit`: valor lógico de un bit, distinto de asumir que cada valor ocupa un byte.
- `BitArray[N]`: secuencia de N bits de tamaño fijo.
- `BitSet[N]`: conjunto de bits indexados en un dominio fijo.
- `BitField`: vista/agrupación tipada de campos de bits con rangos y máscaras comprobados.
- `PackedStruct`: struct con layout empaquetado solicitado explícitamente.
- `Flags[T]`: conjunto tipado de flags cuando las operaciones y bits permitidos estén definidos.

La especificación de estas representaciones debe fijar orden de bits, endianess, alineamiento, padding, cruces de palabra, accesos no alineados, atomicidad y comportamiento concurrente. Un campo empaquetado no autoriza accesos inseguros ni elimina la verificación de límites. `Int4`/`UInt4` podrán almacenarse empaquetados solo con reglas explícitas de layout y acceso.

### Otros tipos y capacidades numéricas

- `Gradient[T]`, `Variable[T]` y tipos de contexto/grafo de autodiferenciación son tipos de dominio para diferenciación automática; no son aliases de Float.
- Los tensores y arreglos multidimensionales se documentan en [coleciones_estructuras.md](coleciones_estructuras.md), incluyendo `Tensor[T, N]`, `NDArray[T, N]`, matrices, vectores y variantes sparse.
- Los tipos de texto Unicode avanzados, como `Rope` o vistas por grafemas, se documentan junto con las estructuras y APIs de texto en [coleciones_estructuras.md](coleciones_estructuras.md). `Char` sigue siendo un escalar Unicode y no equivale a un grafema.

### Reglas de integración y aceptación

1. Cada tipo debe tener semántica normativa: dominio de valores, layout, alineamiento, operaciones, conversiones, errores y comportamiento de overflow/redondeo.
2. Los tipos con almacenamiento dinámico deben integrarse al modelo de recursos con identidad de asignación, propietario, inicialización, allocator compatible y Drop exactamente una vez.
3. Los tipos compuestos deben preservar movimientos parciales, préstamos, aliasing y destrucción recursiva.
4. Los genéricos deben especializarse en IR/backend sin perder identidad de propietario ni contratos de layout/Drop.
5. C y ASM consumen las mismas operaciones verificadas. Si un target no soporta una operación, se rechaza antes de emitir código; no se permite aproximación semántica ni fallback.
6. Cada familia requiere pruebas positivas y negativas, pruebas de límites y overflow, ejecución diferencial C/ASM en el subconjunto soportado y sanitizadores aplicables.
7. La presencia en este catálogo significa plan de diseño, no disponibilidad en v0 ni soporte completo.


## Magnitudes físicas y cantidades dimensionales (planificadas)

El subsistema de fórmulas nativas podrá ofrecer cantidades físicas con magnitud y dimensión verificadas en compilación. La propuesta inicial usa las siete dimensiones base SI (longitud, masa, tiempo, corriente eléctrica, temperatura termodinámica, cantidad de sustancia e intensidad luminosa) y tipos/metadatos dimensionales para cantidades derivadas. Los nombres de unidades como `m`, `kg`, `s`, `A`, `K`, `mol` y `cd` representan unidades, no tipos numéricos independientes: unidades distintas de una misma dimensión deberán convertirse mediante factores definidos y verificables.

Tipos conceptuales previstos (no habilitados en v0): `Quantity[T, Dimension]`, `Vector[T, Dimension]`, `Point[T, Dimension]` y `Angle`. La magnitud numérica subyacente y su representación/precisión deben quedar definidas por el tipo numérico y el target; `Dimension` es metadato de compilación y no debe imponer un coste runtime si el programa no solicita comprobaciones dinámicas.

Reglas dimensionales previstas:
- multiplicar cantidades suma sus exponentes dimensionales;
- dividir cantidades resta sus exponentes;
- sumar/restar requiere dimensiones compatibles y conversión de unidad definida;
- potencias y raíces solo se aceptan cuando el resultado dimensional sea representable según la política exacta que se especifique;
- puntos geométricos y vectores no son intercambiables: restar dos puntos puede producir un vector, pero sumar dos puntos no se habilita automáticamente.

La implementación debe definir representación exacta de exponentes, unidades derivadas, factores de conversión, precisión/redondeo y comportamiento de overflow. No asumir que `double` es la representación universal ni introducir conversiones silenciosas. Véase [formulas_nativas.md](formulas_nativas.md). Todo este apartado es diseño planificado, no soporte implementado.

## Decisiones de identidad y nombres canónicos

Las decisiones normativas detalladas están en [contratos_tipos.md](contratos_tipos.md), sección 12, y su inventario de estado en [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md):

- `String` es el propietario de un buffer UTF-8; `str` es una vista prestada inmutable. Son tipos distintos, no se unifican ni convierten implícitamente. El type checker ya aplica identidad nominal exacta; el soporte integral de préstamos/vistas continúa pendiente.
- `List[T]` es la secuencia dinámica canónica. `Vector[T]` no se aprueba como alias ni como contenedor alternativo; `VectorN[T]` identifica el vector matemático. `Vector[T,Dimension]` no es forma canónica.
- `Array[T,N]` exige un argumento de tipo y uno constante. No está habilitado porque el AST/type checker actual no representa const generics.
- `Byte` se define como alias exacto de `UInt8`; `Color` y `Pixel` se reservan como tipos nominales con contratos propios. Las grafías abreviadas `i8/u8/f32/f64` no son nombres canónicos habilitados.
- Los tipos numéricos registrados no comparten automáticamente operadores. En la implementación auditada, `require_numeric` acepta solo `Int` y `Float`; las reglas de overflow, conversiones, división, resto, bitwise, shifts y redondeo deben cerrarse antes de ampliar operaciones.

Estas decisiones fijan identidad y clasificación; no adelantan soporte de runtime, layout, IR, backend o certificación.

---

## Cierre documental de las ocho familias

La especificación normativa completa de las familias está centralizada en [contratos_tipos.md](contratos_tipos.md), secciones 1–13. Este documento mantiene la explicación y el roadmap; no duplica firmas normativas ni declara soporte por aparecer un nombre en el catálogo.

Las ocho familias se consideran documentadas bajo estos límites:

1. **Algebraicos:** Option/Result, Struct y Enum tienen reglas de variante activa, inicialización, movimiento, extracción, propagación, layout y Drop. La implementación sigue siendo parcial por especialización.
2. **Agregados y vistas:** Array[T,N], Tuple, Slice y Range tienen reglas de longitud, límites, layout, inicialización parcial y préstamos. La sintaxis/lowering integral aún es una etapa separada.
3. **Colecciones:** List/Map/Set/SortedMap/SortedSet/Deque tienen invariantes de propiedad y requisitos de hashing/orden, invalidación y errores. Las especializaciones observadas no prueban genéricos universales.
4. **Propiedad y concurrencia:** Box/Shared/Weak/Mutex/Future tienen obligaciones de identidad, transferencia, destrucción, sincronización y cancelación. No se afirma que async o concurrencia estén completos.
5. **Nominales y dominio:** alias y nominales son categorías distintas. Byte, Char, Unit, Never y tipos como Color/Pixel/Duration requieren invariantes, conversiones y ABI definidos antes de habilitarse.
6. **Numéricos avanzados:** BigInt, formatos flotantes, decimal, racional, complejo y tipos de bits requieren formato, precisión, redondeo, errores y layout por target.
7. **Científicos y multidimensionales:** Quantity, Point, VectorN, Matrix, Tensor y sparse requieren reglas dimensionales, shape/strides, broadcasting y vistas. No implican GPU o autodiff.
8. **Funcionales y asíncronos:** funciones como valores, closures, Future, generadores y streams requieren reglas de captura, escape, suspensión, cancelación y Drop.

La matriz de conformidad y los pendientes explícitos se mantienen en INVENTARIO_TIPOS.md, sección 18. Ninguna de estas descripciones habilita por sí misma sintaxis, frontend, IR, runtime o backend. La implementación debe seguir el orden de fases vigente y los agentes deben respetar el estado real observado en el código.
