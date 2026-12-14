# Contratos funcionales del sistema de tipos de Vega

> **Autoridad:** este documento contiene los contratos detallados del sistema de tipos de Vega v0 y desarrolla las decisiones generales de [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md). `docs/tipos.md` es el catálogo y la matriz de estado; `docs/coleciones_estructuras.md` desarrolla el roadmap de contenedores. Ninguno de esos catálogos puede redefinir silenciosamente un contrato establecido aquí. Las firmas marcadas **PROPUESTA** o **PENDIENTE** no forman parte de la API v0 habilitada. La presencia de una firma en el frontend no demuestra que tenga lowering, runtime o soporte de backend.

## 1. Reglas comunes para todos los tipos

Cada tipo debe especificar, sin excepciones:

1. Dominio de valores válidos y representación lógica.
2. Parámetros genéricos, aridad y restricciones de cada parámetro.
3. Operaciones disponibles y sus firmas/modos `read`, `mut`, `own`.
4. Si cada operación copia, presta, mueve, clona o destruye argumentos/resultados.
5. Reglas de mutabilidad y aliasing.
6. Layout, alineamiento, tamaño fijo/dinámico y ABI cuando aplique.
7. Errores, fallos de asignación, límites y estados inválidos.
8. Interacción con genéricos, traits, structs, enums, Option/Result y colecciones.
9. Reglas de iteración, invalidación de vistas e identidad de recursos.
10. Pruebas positivas, negativas, de límites y diferenciales C/ASM.

### 1.1 Modos y propiedad

- `read T`: acceso de solo lectura; no transfiere propiedad.
- `mut T`: préstamo mutable exclusivo; no transfiere propiedad.
- `own T`: transfiere la propiedad al parámetro.
- Los tipos `Copy` se copian según sus reglas; los no-`Copy` se mueven.
- `.clone()` es explícito y solo existe si el tipo implementa `Clone`.
- Una vista no posee el buffer/elementos. No puede almacenarse en un agregado propietario ni escapar de su origen salvo una regla de retorno `from` expresamente admitida.
- Ninguna operación de colección puede inventar aliasing, compartir silenciosamente, ni reconstruir ownership fuera de la semántica verificada.

### 1.2 Resultados y errores

- La ausencia se expresa con `Option[T]`; el fallo recuperable, con `Result[T,E]`.
- Una búsqueda normal que puede no encontrar un elemento devuelve `Option`, no un valor centinela.
- Los fallos de asignación deben tener una política uniforme y observable. Las APIs que los exponen deben devolver `Result`; no se permite dejar un contenedor parcialmente actualizado.
- `unwrap`/`expect` son operaciones explícitas que pueden terminar la ejecución por ausencia/error; no sustituyen el manejo normal de `Option`/`Result`.

### 1.3 Traits estructurales relevantes

- `Copy`: copia implícita permitida por las reglas del tipo.
- `Clone`: duplicación explícita.
- `Eq`: igualdad de equivalencia reflexiva, simétrica y transitiva.
- `Hash`: hash coherente con `Eq`; si `a == b`, sus hashes deben ser iguales.
- `Ord`: orden total coherente con `Eq`, para colecciones ordenadas.
- `Send`: transferencia segura entre hilos.
- Una implementación de `Eq`, `Hash` u `Ord` debe ser estable mientras el valor esté almacenado como clave/contenido de una colección que dependa de ella.

### 1.4 Terminología y reglas de composición

Para evitar que los documentos usen palabras distintas para la misma garantía, se aplican estas definiciones en todo el proyecto:

- **Tipo:** conjunto de valores válidos y operaciones admitidas. El nombre registrado en el parser/typeck no demuestra que exista una representación ejecutable.
- **Valor:** instancia concreta de un tipo durante la ejecución.
- **Propiedad exclusiva:** en un valor no-`Copy` ordinario existe un único propietario responsable de su vida útil; un movimiento transfiere esa responsabilidad y no duplica el valor. Los handles `Shared[T]` constituyen la excepción explícita de propiedad compartida y solo se rigen por su contrato específico; nunca aparecen por inferencia ni por asignación ordinaria.
- **Préstamo/vista:** acceso temporal a un valor o región propiedad de otro. `read` no modifica; `mut` exige exclusividad. Una vista no se convierte en propietaria por almacenarse, copiarse o pasar por un backend.
- **Recurso:** valor cuya vida útil requiere una acción de destrucción/liberación. Su Drop debe ejecutarse exactamente una vez, salvo que haya sido movido a un nuevo propietario.
- **Composición:** un tipo compuesto conserva recursivamente las reglas de sus campos, elementos o payloads. Solo la variante activa de un tipo suma contiene payload vivo; solo los campos/elementos inicializados participan en lectura, movimiento y Drop.
- **Combinación genérica:** cada parámetro debe satisfacer las cotas exigidas por la operación concreta. No se infiere `Copy`, `Clone`, `Eq`, `Hash`, `Ord` o `Send` por el mero hecho de estar dentro de otro tipo.
- **Soporte:** se informa por separado como **especificado**, **reconocido por frontend**, **bajado a IR/Resource SSA**, **soportado por backend/runtime** y **certificado**. No se abrevia esa cadena a “soportado” si falta alguna etapa necesaria para la afirmación.

Regla general de composición: un agregado, colección o envoltorio no puede ampliar los permisos de su payload. Si un tipo interno es prestado, no-`Copy`, no-`Send` o requiere Drop, el tipo compuesto debe preservar esa restricción y su ciclo de vida. Una combinación no definida expresamente se rechaza de forma conservadora; no se le asigna una semántica por analogía con otro lenguaje.

## 2. Tipos escalares

### 2.1 Enteros

**Tipos normativos:** `Int` = entero con signo de 64 bits; `UInt` = entero sin signo de 64 bits; `Int8`, `Int16`, `Int32`, `Int64`, `Int128`; `UInt8`, `UInt16`, `UInt32`, `UInt64`, `UInt128`; `IntPtr` y `UIntPtr` con anchura del target.

**Semántica normativa de v0:**

- Las operaciones aritméticas enteras son de precisión fija y **overflow checked**. Si el resultado matemático no cabe en el tipo, se produce un trap/panic determinista; nunca wrapping, saturación ni comportamiento indefinido implícito.
- `+`, `-` y `*` deben detectar overflow. La negación de un mínimo con signo también falla de forma controlada.
- La división entera trunca hacia cero. El resto satisface `a == (a / b) * b + (a % b)` cuando la división es válida y conserva el signo del dividendo.
- División o resto por cero, `MIN / -1` en tipos con signo y cualquier resultado no representable producen trap/panic.
- Los desplazamientos, cuando se incorporen, exigirán un conteo menor que la anchura del tipo. El desplazamiento izquierdo será checked respecto al rango; no se usa para ocultar overflow.
- No hay promoción aritmética implícita entre anchuras ni entre signed/unsigned. Ambos operandos deben tener el mismo tipo entero después de la inferencia contextual.
- `IntPtr`/`UIntPtr` dependen del target y se reservan para tamaños, offsets, longitudes e índices de plataforma; no sustituyen anchuras portables de formatos o protocolos.

**Estado del compilador:** el catálogo builtin actual incluye `Int`, `Int8/16/32/64` y `UInt`, `UInt8/16/32/64`, pero no `Int128`, `UInt128`, `IntPtr` ni `UIntPtr`. Los literales enteros se tokenizan como `i64` y se infieren como `Int`; no hay literales con sufijo, hexadecimales, binarios ni octales. El parser no tiene expresión de cast `as`. Typeck permite aritmética solo para `Int` y `Float`; no permite todavía usar los enteros explícitos aunque sus nombres estén registrados. La representación de literales tampoco puede expresar el valor positivo (2^{63}) que se necesita para escribir directamente `-9223372036854775808` como un único literal negativo.

**Integración y brechas:** Verified scalar IR ya modela `Checked` y ASM de producción exige esa política para `Int` en suma, resta, multiplicación y negación. El emisor C escalar verificado que aplica checked está bajo `cfg(test)`; el C de producción aún no tiene una ruta general de aritmética escalar verificada. La división/resto no están en el conjunto de operaciones de Verified scalar IR; el codegen AST histórico usa helpers C, pero no forma parte de producción. La división/resto y la detección de overflow deben quedar en una ruta verificada común antes de declarar paridad completa. Las anchuras de 8/16/32/128 bits, unsigned y pointer-sized requieren tipos IR, lowering, layout, C, ASM y pruebas de límites.

### 2.2 Punto flotante

**Tipos normativos:** `Float` y `Float64` son IEEE-754 binary64; `Float32` es IEEE-754 binary32. `Float16`, `BFloat16` y `Float128` son ampliaciones futuras, no tipos v0 disponibles.

**Semántica normativa:**

- Las operaciones básicas observan IEEE-754, con redondeo predeterminado round-to-nearest, ties-to-even.
- Se preservan los valores finitos, subnormales, infinitos, NaN y ceros con signo conforme al formato. La división por cero produce infinito o NaN según IEEE-754; no usa el trap entero.
- Las comparaciones siguen IEEE-754: cualquier comparación ordenada con NaN es falsa; NaN no es igual a sí mismo; `+0.0 == -0.0`.
- No se promete reproducibilidad bit a bit entre arquitecturas para operaciones trascendentales ni se habilitan optimizaciones fast-math que alteren las reglas observables anteriores.
- Las conversiones entre precisión flotante y entre entero/flotante son explícitas y su política de redondeo/rango debe ser comprobada o indicada en el nombre de la operación. No se permite conversión implícita con pérdida silenciosa.
- Float no implementa los traits `Eq`, `Hash` ni `Ord` en v0: NaN rompe la reflexividad requerida por Eq y la igualdad IEEE no define por sí sola una clave hash/ordenada coherente. Los operadores `==`/`!=` siguen la comparación IEEE parcial. Su uso como clave requiere un wrapper con política canónica de NaN y cero con signo.
- El operador `%` no está definido para Float en v0; el frontend debe rechazarlo, no dejar que llegue a un backend que no lo implementa.

**Estado del compilador:** typeck registra `Float`, `Float32` y `Float64`, pero `require_numeric` acepta actualmente solo `Int` y `Float`; por tanto, `Float32/64` no tienen operadores aritméticos de frontend. El literal decimal se convierte a `f64` en el lexer y se infiere como `Float`. Verified IR modela F64 y `FloatIeee`, pero no hay backend de producción C/ASM que certifique operaciones Float: el emisor escalar C de bajo nivel está bajo `cfg(test)` y no forma parte del pipeline de producción; ASM rechaza F64. Typeck permite hoy `%` sobre Float por su regla aritmética general, pero el codegen AST histórico lo rechaza; debe cerrarse esa aceptación. No hay literal float32, notación científica ni APIs generales de conversión certificadas.

### 2.3 Bool, Char, Unit y Never

- `Bool` tiene exactamente dos valores. `not` invierte el valor; `and` y `or` son de cortocircuito: el operando derecho solo se evalúa cuando es necesario. XOR puede añadirse como operador explícito, no se confunde con `or`.
- `Char` es un escalar Unicode válido (U+0000..U+10FFFF excluyendo U+D800..U+DFFF), no un byte UTF-8 ni un grafema. Conversión desde entero valida el rango; conversión a texto codifica UTF-8.
- `Unit` tiene un único valor y representa ausencia de dato útil; no es un recurso.
- `Never` no tiene valores y representa una expresión que no retorna normalmente. Se unifica como tipo inferior en ramas/retornos, pero no es alias de Unit.

**Estado del compilador:** `Bool` es builtin y tiene literales. No existe literal `Char` ni token de comilla simple; el nombre `Char` está registrado pero no hay API de construcción/conversión ni soporte backend completo. `Unit` se reconoce como tipo y retorno vacío. `Never` es un tipo interno del type checker, no figura en el catálogo builtin y no es todavía un tipo de anotación de usuario. La IR escalar y ASM soportan Bool; el soporte de XOR no está en AST.

### 2.4 Operadores y conversiones: contrato común

- Los operandos aritméticos deben tener el mismo tipo numérico concreto; no se insertan conversiones ni promociones implícitas.
- Comparaciones solo están definidas para pares del mismo tipo y para traits que declaren la operación. Los flotantes siguen las reglas IEEE-754 anteriores.
- `and`/`or` evalúan de izquierda a derecha y cortocircuitan; los backends deben conservar el orden y no evaluar el operando omitido.
- La conversión segura total puede expresarse mediante una conversión explícita solo si el compilador demuestra que todo valor de origen es representable en destino. Una conversión potencialmente fallida devuelve `Result[Destino, ErrorDeConversion]` (o error tipado equivalente) y nunca trunca ni cambia de signo silenciosamente.
- `as` no está habilitado en la gramática v0 actual. `.try_into()`, `.into()` y conversiones numéricas generales son diseño objetivo, no APIs implementadas.
- `String.to_int()` es la única conversión de texto numérica registrada en el frontend y devuelve `Result[Int, Error]`. No debe confundirse con una conversión genérica de tipos numéricos.
- El frontend debe rechazar métodos desconocidos. La resolución provisional de métodos no registrados a `Dyn` no constituye una extensión válida del lenguaje y debe cerrarse antes de certificar contratos.

## 3. String y str

### 3.1 Modelo

- `String` posee su buffer de bytes UTF-8, puede crecer y es responsable de liberarlo exactamente una vez.
- `str` es una vista prestada e inmutable del mismo formato; no posee ni libera el buffer.
- `len()` significa longitud en bytes UTF-8 (`UIntPtr` en el contrato final). No significa número de escalares Unicode ni grafemas. Los offsets de bajo nivel también son bytes.
- Las APIs por escalar Unicode o grafema deben nombrar explícitamente esa unidad. Truncar, insertar o eliminar solo puede operar en límites UTF-8 válidos.
- Mutar/reasignar un String no puede ocurrir mientras existan préstamos incompatibles.
- Toda construcción desde bytes externos/FFI debe validar UTF-8 antes de crear un `String`. La validación física actual de `lg_str` comprueba puntero/longitud/ownership, pero no valida por sí sola la codificación UTF-8.

### 3.2 API reconocida actualmente por el frontend

El type checker y el checker de ownership reconocen actualmente estas firmas. Que una llamada esté tipada no garantiza que todos los backends la puedan bajar; la cobertura de ejecución se especifica en `docs/BACKENDS_C_ASM.md`.

| Tipo | Operación | Resultado | Modo del receptor/argumentos |
|---|---|---|---|
| `String` | `len()` | `Int` | `read` |
| `str` | `len()` | `Int` | `read` |
| `String`, `str` | `is_empty()` | `Bool` | `read` |
| `String`, `str` | `to_int()` | `Result[Int, Error]` | `read` |
| `String` | `push(value)`, `push_str(value)` | `Unit` | receptor `mut`, argumento `read` |
| `String` | `insert(index, value)` | `Unit` | receptor `mut`, dos argumentos `read` |
| `String` | `truncate(index)`, `clear()` | `Unit` | receptor `mut`; `truncate` recibe `read` |
| `String` | `clone()` | `String` | `read`; clonación explícita |

La firma que reconoce hoy typeck para `len()` es `Int`, pero la especificación v0 reserva `UIntPtr` para longitudes, capacidades e índices de plataforma. Por tanto, `Int` es una discrepancia de implementación que debe corregirse. El runtime actual almacena la longitud en bytes; la unidad normativa queda fijada en bytes UTF-8. La unificación del type checker debe exigir identidad nominal exacta: `String` y `str` son incompatibles sin una operación de préstamo explícita. El checker de ownership conserva además el origen y la duración de cada vista. No existe conversión implícita en ninguna dirección.

La ruta ASM de String admite el subconjunto documentado en `BACKENDS_C_ASM.md`: literales UTF-8, concatenación, impresión, asignación/reemplazo, movimientos, ramas, bucles, parámetros `own`/`read` y retornos propietarios. No debe inferirse que los métodos de mutación tipados arriba ya tienen lowering nativo. La cobertura C también debe leerse desde la tabla de backends y sus pruebas.

### 3.3 API de texto prevista, aún no habilitada como contrato v0

- Lectura: `byte_len() -> UIntPtr`, `contains(pattern: read str) -> Bool`, `starts_with(pattern: read str) -> Bool`, `ends_with(pattern: read str) -> Bool`.
- Búsqueda: `find(pattern: read str) -> Option[UIntPtr]`, con offset expresado en bytes.
- Vista: `as_str() -> str from self`, solo cuando el análisis de procedencia y lifetimes pueda demostrar el préstamo.
- Mutación adicional: `remove(byte_index: UIntPtr) -> Char`, `replace(old: read str, new: read str) -> String`.
- Operaciones por escalar Unicode o grafema deben ser APIs separadas; no reutilizar offsets de bytes.
- Los índices de bytes deben caer en límites UTF-8. Ninguna operación puede producir UTF-8 inválido.
- Las APIs futuras que asignen memoria deben definir su error recuperable o su política explícita de terminación.

## 4. Option[T] y Result[T,E]

### 4.1 Option[T]

**Dominio normativo:** `None` no contiene payload; `Some(value)` contiene exactamente un valor inicializado de tipo T. No existe `null`, y el tag determina cuál payload está vivo.

**Operaciones y reglas:**

- `is_some()` y `is_none()` observan el tag sin consumir el Option.
- `unwrap()` consume el Option y mueve T si la variante es Some. Sobre None produce trap/panic determinista. No copia un payload propietario.
- `?` sobre Option[T] solo es válido en una función que retorna Option[U]. Some(v) continúa con v; None retorna None desde la función actual, ejecutando antes los drops requeridos.
- `match` debe cubrir Some y None, o incluir un brazo catch-all.
- La destrucción de Some ejecuta Drop únicamente sobre su payload inicializado; None no ejecuta Drop de payload.

**Frontend actual:** typeck registra las variantes Some/None, `is_some()`, `is_none()`, `unwrap()`, propagación `?` y exhaustividad. El checker clasifica unwrap como consumo. El frontend no expresa todavía cotas generales Clone ni todos los helpers de Option.

**Backends:** C Resource SSA soporta Option como resultado de operaciones Map dentro de especializaciones concretas. ASM soporta Option solo para payloads del subconjunto de Map/List/String/Int/Bool que acepta su runtime especializado. Esto no constituye lowering universal de Option[T] ni habilita Result[T,E] general. El runtime contiene el helper `lg_str_to_int`, pero la llamada a `String.to_int` está en el generador AST histórico de C, que está bajo `cfg(test)` y no es el backend de producción. No declarar `String.to_int` integrado en C/ASM de producción hasta conectarlo a Resource SSA.

### 4.2 Result[T,E]

**Dominio normativo:** `Ok(value)` contiene exactamente un payload T inicializado; `Err(error)` contiene exactamente un payload E inicializado. Solo el payload de la variante activa está vivo y debe destruirse.

**Operaciones y reglas:**

- `is_ok()` y `is_err()` observan el tag sin consumir Result.
- `unwrap()` consume Result. Ok(v) mueve T; Err(e) descarta/destruye E y produce trap/panic determinista.
- `?` sobre Result[T,E] solo es válido en una función que retorna Result[U,F]. Ok(v) continúa con v; Err(e) se convierte a F mediante una implementación From[E] for F verificada y retorna Err(converted). No hay conversión implícita sin implementación.
- `match` debe cubrir Ok y Err, o incluir un brazo catch-all.
- La destrucción y las transferencias afectan únicamente al payload activo. No se interpreta memoria inactiva de la unión como valor ni se destruye dos veces.

**Frontend actual:** typeck registra Ok/Err, is_ok/is_err, unwrap y `?`; verifica la conversión From requerida por `?` cuando los tipos de error difieren. El checker trata unwrap como consumo. Los atributos/macros `@from` y `@derive(Error)` no deben darse por disponibles solo por aparecer en el diseño.

**Backends:** no hay soporte general de Result[T,E] en los backends de producción para cualquier T/E. C Resource SSA y ASM tienen Option acotado para resultados de Map. El helper runtime de conversión a entero existe, pero `String.to_int()` solo está conectado al generador AST histórico de pruebas, no al backend de producción. La ruta ASM actual no ofrece Result general. La presencia de enums genéricos en el frontend no implica layout, lowering, Drop y codegen integral.

## 5. Agregados y vistas

### 5.1 Array[T,N]

- Longitud fija N en el tipo; almacenamiento contiguo según layout verificado.
- Acceso indexado, `len`, `get`, iteración y vistas prestadas.
- Límites comprobados salvo que el compilador demuestre estáticamente el rango.
- Movimiento/reasignación por elemento según estado de inicialización.
- Drop recursivo solo de elementos inicializados; admite inicialización parcial segura.
- `N=0` debe tener semántica definida.

### 5.2 Tuple[T1,...,Tn]

- Aridad y tipos fijos; acceso posicional y destructuración por patrón.
- Layout/alineamiento definidos; movimientos parciales y Drop por campo.
- Hash/Eq/Ord/Copy/Clone solo si todos los campos satisfacen el trait y la semántica del trait.

### 5.3 Struct y Enum

**Contrato normativo:**

- Struct contiene campos tipados. Cada campo tiene estado de inicialización independiente; los movimientos parciales invalidan solo el campo movido. La reasignación lo reinicializa.
- Enum es una suma discriminada cerrada: cada valor tiene exactamente una variante activa. Solo el payload de esa variante existe como valor y participa en lectura, movimiento y Drop.
- Los constructores deben inicializar todos los campos/payloads requeridos. Si una construcción falla después de inicialización parcial, se destruyen exactamente los campos ya inicializados, en orden de destrucción inverso.
- `match` es exhaustivo. Para enums conocidos deben cubrirse todas las variantes o usarse catch-all; para Bool deben cubrirse true y false o catch-all.
- Un patrón que extrae un campo propietario lo mueve cuando el contexto exige propiedad; no puede duplicarlo implícitamente. Los patrones de lectura requieren un contrato de préstamo explícito.
- Layout, discriminante, padding y alineamiento pertenecen al perfil de target verificado, no a una suposición del backend.
- Derivaciones Copy/Clone/Eq/Hash/Ord/Send son estructurales solo cuando todos los campos/variantes satisfacen el trait y sus invariantes.

**Estado actual:** AST/parser/typeck admiten declaraciones Struct/Enum, variantes unitarias y con payload posicional/nombrado, genéricos y patrones. Typeck comprueba exhaustividad para enums conocidos y Bool. Verified IR conserva declaraciones y layouts fuente y existen planes parciales de layout/Drop. No obstante, Resource SSA C rechaza declaraciones de usuario Struct/Enum en el pipeline actual y ASM no genera agregados generales. Por tanto, el contrato semántico está fijado, pero la integración de producción de agregados sigue pendiente.

### 5.4 Slice[T] y str

- Vistas prestadas con dirección, longitud, límites, origen y LoanId.
- No poseen ni destruyen los elementos/buffer.
- No se almacenan en campos propietarios ni sobreviven al origen.
- Reallocation o mutación estructural incompatible queda bloqueada mientras la vista esté viva.

## 6. Colecciones dinámicas

Las operaciones concretas, algoritmos y contratos detallados se desarrollan en `docs/coleciones_estructuras.md`. Esta sección fija los invariantes de tipos y composición.

### 6.1 List[T]

**API reconocida actualmente por typeck/checker:** `len() -> Int`, `is_empty() -> Bool`, `push(value: own T) -> Unit`, `pop() -> Option[T]`, `get(index: Int) -> Option[T]`, `contains(value: read T) -> Bool`, `clear() -> Unit` y `clone() -> List[T]`. Los modos del receptor son `read` para consultas/clonación y `mut` para `push`, `pop` y `clear`.

**Semántica que ya puede afirmarse:** `push` transfiere el elemento al contenedor; `pop` es una extracción mutable que devuelve el elemento en `Option`; `clear` destruye los elementos vivos. La firma `get -> Option[T]` está registrada, pero no debe interpretarse como préstamo genérico: el checker clasifica su resultado como propietario y el sistema actual no expresa aún una vista genérica de elemento.

**Pendiente crítico:** definir una única semántica segura para `get` con T no-`Copy` (por ejemplo, `T: Clone` con copia explícita o una vista prestada ligada al List). Typeck debe comprobar la cota o el préstamo elegido; no se permite generar una copia propietaria implícita de T sin contrato. También deben definirse `iter`, `iter_mut`, `into_iter`, `get_cloned`, capacidad/reserva y fallos.

**Backend:** C tiene el subconjunto Resource SSA `List[Int]`; ASM utiliza listas auxiliares para Map y limita la indexación a `List[Int]`. No declarar `List[T]` genérico completo ni extrapolar soporte de Map a una implementación general de List.

### 6.2 Map[K,V]

**Contrato de la implementación existente (Resource SSA, C y ASM):** `Map[K,V]` es un mapa hash propietario. Las operaciones siguientes describen la API que reconoce hoy el compilador y los emisores; no implican soporte de cualquier combinación genérica.

| Operación | Firma tipada actual | Semántica de propiedad |
|---|---|---|
| `len()` | Typeck actual: `Int`; objetivo normativo: `UIntPtr` | Número de pares vivos. La firma `Int` es una discrepancia que debe corregirse antes de declarar coherencia con v0. |
| `is_empty()` | `Bool` | Indica si no hay pares vivos. |
| `insert(key, value)` | `Unit`; receptor `mut`, argumentos `own K` y `own V` | Consume clave y valor. Inserta o actualiza. Si la clave ya existe, conserva la clave almacenada, destruye la clave entrante equivalente y destruye/reemplaza el valor anterior; no devuelve el valor anterior. |
| `get(key)` | `Option[V]`; receptor y clave `read` | Si existe, produce una copia propietaria del valor almacenado. Para valores no-`Copy`, la implementación usa la operación de clonación especializada; no es una vista ni un préstamo del mapa. |
| `contains_key(key)` | `Bool`; receptor y clave `read` | Comprueba existencia sin consumir la clave de consulta. |
| `remove(key)` | `Option[V]`; receptor `mut`, clave `read` | Elimina la entrada, destruye la clave almacenada y mueve el valor fuera del mapa. Si no existe, devuelve `None`. |
| `keys()` | `List[K]`; receptor `read` | Crea una lista propietaria con copias/clones de las claves vivas. |
| `values()` | `List[V]`; receptor `read` | Crea una lista propietaria con copias/clones de los valores vivos. |
| `clear()` | `Unit`; receptor `mut` | Destruye claves y valores vivos y libera el almacenamiento interno del mapa. |
| `clone()` | El frontend infiere `Map[K,V]` | El checker registra el método genérico, pero Resource SSA no tiene actualmente una instrucción `MapClone`; no declararlo disponible en los backends hasta conectar y probar su lowering. |

**Restricciones reales y brechas del compilador:**

- La implementación Resource SSA de C y ASM solo admite claves con implementación verificada para `Int` o `String`. Otras claves se rechazan; no se infiere `Hash`/`Eq` para tipos arbitrarios.
- Los valores admitidos por los emisores son `Int`, `Bool`, `String` y especializaciones recursivas admitidas de `List`/`Map`. La aceptación es por especialización concreta y lowering disponible, no por el mero hecho de que el tipo sea genérico.
- `get`, `keys`, `values` y `clone` generan resultados propietarios mediante clonación. La firma genérica de typeck no expresa actualmente cotas explícitas `K: Clone`/`V: Clone`; antes de ampliar el catálogo debe hacerse que el sistema de traits/monomorfización compruebe las obligaciones de clonación y rechace tipos sin implementación.
- El código de Resource SSA y los backends tienen operaciones explícitas para `get`, `contains_key`, `keys`, `values`, `len`, `is_empty`, `insert`, `remove` y `clear`. Las identidades de clave y valor son independientes; las transferencias, reemplazos y destrucciones se verifican desde Resource SSA.
- El runtime actual usa hashing con semilla y direccionamiento abierto. El almacenamiento de entradas y las proyecciones implementadas conservan el orden de inserción en los casos probados; la especificación pública de Map sigue sin prometer orden de iteración hasta que esa decisión sea normativa.
- Los fallos de reserva del runtime actual siguen la ruta de panic/terminación; no existe todavía una API pública `try_reserve`/`try_insert` con `Result` ni garantía transaccional recuperable.
- C y ASM deben rechazar antes de emitir código toda especialización, operación o contrato Hash/Eq que no puedan verificar y bajar. No existe fallback al AST ni entre backends.

**Operaciones todavía no habilitadas como API estable:** `clone` en los backends de producción (no tiene instrucción Resource SSA propia), `get_mut`, `remove_entry`, `get_cloned`, `keys_cloned`, `values_cloned`, `iter`, `iter_mut`, `into_iter`, `capacity`, `reserve`, `try_reserve`, `try_insert` y `shrink_to_fit`. Algunas podrían derivarse de las operaciones actuales, pero no deben documentarse como disponibles hasta definir sus firmas, préstamos, errores y pruebas.

**Reglas de reemplazo y destrucción verificadas en la implementación actual:**

- Insertar una clave nueva crea identidades dinámicas distintas para clave y valor.
- Insertar una clave equivalente no aumenta la longitud; se conserva la clave ya almacenada y se reemplaza el valor.
- La identidad del valor anterior se retira y su Drop se ejecuta antes de instalar el nuevo valor.
- Eliminar mueve el valor al `Option` resultado, retira las identidades de clave/valor y destruye la clave almacenada.
- `clear` y Drop destruyen cada entrada viva y liberan el almacenamiento; los IDs ya retirados no se vuelven a destruir.
- Rehash/reubicación preserva las identidades lógicas de las entradas y no debe ejecutar Drop como si fuese eliminación.

**Criterio para ampliar Map:** cualquier nueva combinación debe tener pruebas positivas y negativas de typeck, Resource SSA, C y ASM; ejecución diferencial; contabilidad de identidades y destrucción recursiva; y diagnósticos explícitos para los tipos/operaciones no soportados. El estado de certificación de Fase 6 se registra en `odd/tasks/phase-6-map.md` y no se extiende a Set/SortedMap/SortedSet/Deque.

### 6.3 Set[T], SortedMap[K,V], SortedSet[T]

- `Set[T]`: requiere `T: Hash + Eq`; no garantiza orden.
- `SortedMap[K,V]`: requiere `K: Ord`. recorrido ordenado y búsqueda/inserción/eliminación con complejidad esperada O(log n) para árbol balanceado.
- `SortedSet[T]`: requiere `T: Ord`. unicidad conforme a comparación.
- Si `Ord` considera iguales dos valores, la colección debe tratarlos como una misma clave/elemento; `Ord` debe ser coherente con `Eq`.
- Operaciones de conjuntos: unión, intersección, diferencia y diferencia simétrica son API propuestas; deben especificar si producen nueva colección o mutan el receptor.

### 6.4 Deque[T]

Superficie propuesta: `len`, `is_empty`, `capacity`, `push_front`, `push_back`, `pop_front`, `pop_back`, `front`, `back`, `get`, `iter`, `iter_mut`, `clear`, `reserve`.

- Inserción toma propiedad; extracción mueve el elemento.
- Wrap-around y crecimiento no alteran la identidad lógica del elemento.
- Reallocation/rotación deben definir invalidación de vistas e iteradores.
- Acceso frontal/trasero vacío devuelve Option, no centinela.

## 7. Indirección y concurrencia

### 7.1 Box[T]

Propiedad única indirecta. Operaciones propuestas: crear mediante API fallible, préstamo read/mut del contenido, mover el Box, recuperar contenido por consumo (`into_inner`) y Drop recursivo. Fallo de asignación no publica un puntero parcialmente inicializado.

### 7.2 Shared[T] y Weak[T]

- `Shared[T]` comparte explícitamente la propiedad mediante handle clonable y conteo de referencias.
- `Weak[T]` no mantiene vivo el valor; `upgrade` devuelve `Option[Shared[T]]`.
- Definir contador fuerte/débil, overflow de contadores, orden de memoria atómico, liberación del valor y del bloque de control.
- El acceso compartido no concede mutabilidad. La mutación exige sincronización explícita.
- Los ciclos de Shared deben evitarse o romperse con Weak; no prometer recolección automática de ciclos.

### 7.3 Mutex[T]

- Bloqueo exclusivo y guard con préstamo mutable del contenido.
- El guard libera el lock en toda salida normal y anticipada representable.
- Definir bloqueo bloqueante/no bloqueante, error de poisoning (si existe), reentrancia y comportamiento de cancelación/unwind.
- `Mutex[T]` no implica que T sea Send; los límites Send deben verificarse estructuralmente.

### 7.4 Future[T]

- Tipo de resultado de async; no se considera completo sin definir poll/waker, pinning o regla equivalente de estabilidad, cancelación, captura de préstamos, Send y Drop de temporales.
- Cancelar debe destruir exactamente una vez los recursos inicializados y no puede dejar préstamos colgantes.
- No permitir vistas prestadas a través de suspensión salvo un modelo de vida útil explícito y verificado.

## 8. Tipos numéricos especializados

Cada familia requiere operaciones y reglas propias; no basta con declarar un alias:

- `BigInt/BigUInt`: aritmética arbitraria, división, resto, bits, parseo/formato, comparación, límites de memoria y fallos de reserva.
- `Float16/BFloat16/Float128`: conversión/redondeo, subnormales, NaN, infinito, excepciones y ABI.
- `Decimal32/64/128/BigDecimal`: escala, precisión, redondeo, overflow, división, comparación y codificación.
- `Rational/BigRational`: normalización, signo, denominador cero, aritmética exacta y crecimiento de numerador/denominador.
- `Complex32/64/128`: operaciones aritméticas, conjugado, módulo, argumento, funciones matemáticas, layout y política de igualdad; no definir orden total natural.
- `Bit/BitArray/BitSet/BitField/Flags/PackedStruct`: orden de bits, endianess, alineamiento, padding, campos que cruzan palabras, atomicidad y accesos no alineados.
- `Quantity[T,Dimension]`, `Vector[T,Dimension]`, `Point[T,Dimension]`, `Angle`: reglas dimensionales, conversiones de unidad, precisión y operaciones geométricas válidas.

### 8.1 Autodiferenciación

Tipos de biblioteca previstos: `Variable[T]`, `Gradient[T]`, `AutodiffContext`, `ComputationGraph`.

Contrato mínimo:

- Definir qué tipos numéricos admiten derivación (inicialmente Float/Float32/Float64 y, si se especifica, Complex).
- `Variable[T]` representa un valor rastreado; `Gradient[T]` representa una derivada compatible con el tipo/shape del valor.
- `AutodiffContext` delimita una sesión de cálculo, política de acumulación y ciclo de vida.
- `ComputationGraph` posee nodos y buffers intermedios; debe definir topología, orden de evaluación, liberación después de backward y comportamiento ante errores.
- Definir forward-mode y reverse-mode, acumulación de gradientes, gradientes dispersos, operaciones no diferenciables, derivadas en límites y reglas para valores constantes.
- El grafo no puede introducir ciclos de ownership ni retener memoria indefinidamente. Los nodos/buffers deben tener identidad y Drop verificables.
- No se asume autodiferenciación por declarar Float o Tensor; requiere API/runtime explícitos y operaciones registradas.

### 8.2 Magnitudes, unidades y tipos geométricos

Tipos conceptuales: `Quantity[T, Dimension]`, `Vector[T, Dimension]`, `Point[T, Dimension]`, `Angle`.

- `Dimension` debe ser metadato de compilación con representación exacta de exponentes dimensionales.
- Suma/resta exige dimensiones compatibles y conversión de unidades definida.
- Multiplicación/división compone dimensiones; potencias/raíces requieren exponentes representables.
- `Point - Point -> Vector`; sumar dos puntos no se habilita por defecto. `Point + Vector -> Point`.
- `Angle` debe fijar unidad canónica y conversiones; no mezclar grados/radianes silenciosamente.
- Definir precisión, redondeo, overflow y factores de conversión; no asumir Float64 universal.
- Las siete dimensiones SI base y unidades derivadas deben ser reproducibles y versionadas en el catálogo.

### 8.3 Vectores matemáticos, matrices y tensores

Tipos: `VectorN[T]`, `Matrix[T]`, `Tensor[T,N]`, `NDArray[T,N]`, `SparseMatrix[T]`, `SparseTensor[T,N]`.

Contrato funcional mínimo:

- Construcción con shape validado; producto de dimensiones y cálculo de strides comprobados contra overflow.
- Acceso/indexación N-dimensional con límites; slicing y sub-vistas prestadas.
- `shape`, `strides`, `rank`, `size`, `is_contiguous`.
- Operaciones elementwise, broadcast, transpose, reshape, contiguous/copy con condiciones de alias/copia explícitas.
- Operaciones lineales como dot, matmul y reducciones solo para tipos numéricos que las definan.
- Orden de ejes y layout (row-major/column-major), strides positivos/negativos si se admiten, alineamiento y ABI.
- Sparse: formato explícito CSR/CSC/COO, invariantes de offsets/índices, orden, duplicados, ceros explícitos y conversión entre formatos.
- Vistas mantienen préstamo al buffer; reallocation o mutación incompatible bloquea o invalida la vista conforme a reglas verificadas.
- No implicar GPU, SIMD, autodiff o kernels optimizados por el solo hecho de tener Tensor/Matrix.

## 9. Matriz de combinaciones genéricas

Una combinación se admite solo si cada parámetro satisface las restricciones del contenedor/operación y el tipo interno puede almacenarse con las reglas de ownership de Vega.

| Composición | Regla |
|---|---|
| `List[T]`, `Deque[T]`, `Array[T,N]` | T debe ser almacenable; Drop recursivo si T posee recursos. |
| `Map[K,V]` | K: Hash + Eq estable; V almacenable. |
| `Set[T]` | T: Hash + Eq estable. |
| `SortedMap[K,V]` | K: Ord estable; V almacenable. |
| `SortedSet[T]` | T: Ord estable. |
| `Option[T]`, `Result[T,E]` | Payloads almacenables; Drop solo de la variante activa. |
| `Tuple[T1,...,Tn]`, Struct, Enum | Cada campo/payload almacenable; layout y Drop por campo/variante. |
| `Box[T]` | T almacenable; Drop del contenido exactamente una vez. |
| `Shared[T]` | T cumple reglas de compartición; Send/Sync o equivalentes se determinan por traits explícitos, no por nombre. |
| `Mutex[T]` | T protegido por guard; Send se verifica según el contrato de hilos. |
| `Future[T]` | T y todos los estados capturados cumplen reglas de suspensión/cancelación. |

Combinaciones que deben formar parte de las pruebas de integración:

- `List[String]`, `List[Map[String, User]]`, `Deque[Option[String]]`.
- `Map[String, Int]`, `Map[Int, String]`, `Map[String, List[Int]]`, `Map[String, Map[String, Int]]`.
- `Map[UserId, User]`, `Map[Tuple[Int, Int], Float32]` solo si los tipos de clave implementan Hash+Eq estables.
- `Set[String]`, `Set[Tuple[Int, Int]]` si los elementos cumplen Hash+Eq.
- `SortedMap[Int, String]`, `SortedSet[Char]` si cumplen Ord.
- `Option[Result[String, Error]]`, `Result[List[User], Error]`.
- `Array[Option[String], 4]`, tuplas/structs con campos propietarios y enums con payloads propietarios.
- `Box[String]`, `Shared[List[String]]`, `Weak[User]` solo si la composición satisface el contrato de compartición.
- `Mutex[Map[Int, String]]` con acceso exclusivamente a través de guard.
- `Future[Result[String, Error]]` con cancelación y destrucción verificadas.

### 9.1 Combinaciones prohibidas o condicionadas

- `str` y `Slice[T]` no pueden almacenarse como valores propietarios dentro de Map/List/Set/Struct/Enum ni escapar de su propietario.
- `Map[Float,V]` y `Set[Float]` quedan rechazados hasta definir Eq/Hash coherentes para NaN y ceros con signo.
- Una clave cuyo Hash/Eq/Ord puede cambiar mientras está almacenada queda rechazada.
- Tipos externos opacos sin contratos de layout/ownership no se almacenan por valor ni se asumen Send.
- Una composición no adquiere Clone, Copy, Hash, Eq, Ord o Send automáticamente salvo derivación estructural válida.

## 10. Reconciliación obligatoria entre documentación y código

Esta sección registra las brechas que siguen abiertas después de comparar el contrato con `typeck.rs`, `checker.rs`, Resource SSA, los emisores y las tareas de los agentes. No repetir como pendientes las capacidades que ya están conectadas; tampoco elevar una firma frontend a soporte de backend.

### 10.1 Colecciones

1. **Map — API tipada y semántica de runtime:** `insert` retorna `Unit`; al reemplazar conserva la clave almacenada y destruye la clave entrante equivalente y el valor anterior. No devuelve el valor anterior. `remove` devuelve `Option[V]` moviendo el valor y destruyendo la clave almacenada.
2. **Map — lecturas propietarias:** `get` devuelve `Option[V]` clonando el valor encontrado; `keys` y `values` devuelven listas propietarias clonadas. No son vistas prestadas. Typeck no expresa todavía las cotas `Clone` requeridas por estas operaciones; hacer cumplir esas obligaciones es una brecha real antes de ampliar tipos admitidos.
3. **Map — operaciones explícitas en Resource SSA:** existen `MapRead` para `get`, `contains_key`, `keys`, `values`, `len` e `is_empty`; `MapMutate` para `insert`, `remove` y `clear`; y `MapInsert` para literales con IDs distintos de clave y valor. No existe aún `MapClone`; el método genérico reconocido por el frontend no debe declararse soportado por los backends.
4. **Map — restricciones y backends:** C y ASM aceptan claves `Int`/`String` y especializaciones de valor `Int`, `Bool`, `String`, `List` y `Map` admitidas recursivamente. Las combinaciones ejecutadas se enumeran en `docs/BACKENDS_C_ASM.md`; no todas las combinaciones del producto cartesiano están certificadas. ASM limita la indexación de listas auxiliares proyectadas a `List[Int]`.
5. **Map — fallos:** el runtime actual no expone `try_reserve` ni `try_insert` como `Result`; los fallos de reserva siguen su ruta de panic/terminación. Una API recuperable requiere definir consumo/devolución de argumentos y atomicidad.
6. **Longitudes:** typeck todavía devuelve `Int` para `String.len`, `List.len` y `Map.len`, mientras la especificación v0 fija `UIntPtr` para longitudes/capacidades/índices. Es una deuda de implementación; corregir typeck, checker, Resource SSA, backends, biblioteca y pruebas de forma coordinada.
7. **List — lectura de elementos:** typeck registra `get(Int) -> Option[T]`, pero no existe vista genérica prestada ni cota Clone para T propietario. La firma no resuelve por sí sola su semántica; mantener el soporte backend en los subconjuntos documentados.
8. **List — soporte real:** C admite `List[Int]`; ASM usa listas auxiliares en Map y solo indexa `List[Int]`. No afirmar List genérico completo.
9. **Vistas e iteradores:** no existe aún una familia general de referencias/iteradores genéricos para `get_mut`, `iter`, `iter_mut` y operaciones equivalentes. No exponerlas como API estable.
10. **Traits de claves:** aunque `Hash`, `Eq` y `Ord` son nombres de traits reconocidos, el frontend no aplica todavía cotas intrínsecas generales de Map/Set/SortedMap. Los backends aplican restricciones concretas y rechazan claves fuera de su implementación verificada.
11. **Métodos no declarados:** no permitir que la resolución a `Dyn` de métodos desconocidos se interprete como una API válida. Debe producirse diagnóstico o resolverse mediante firma estándar/contrato explícito.

### 10.2 Tipos, escalares y backend

12. **Anchuras numéricas:** el catálogo aprobado documenta `Int128`, `UInt128`, `IntPtr` y `UIntPtr`, pero no están todos en `BUILTIN_TYPES` de typeck. Los nombres de 128 bits y punteros no deben presentarse como aceptados por el compilador actual.
13. **Float y Char:** typeck reconoce nombres `Float32`, `Float64` y `Char`, pero `require_numeric` solo admite `Int` y `Float`; no hay literal Char. La IR escalar modela F64, pero el generador C de bajo nivel que emite F64 está bajo `cfg(test)` y ASM de producción rechaza F64. No afirmar codegen C/ASM de producción para Float.
14. **Box y colecciones adicionales:** `Box`, `Set`, `SortedMap`, `SortedSet` y `Deque` no forman parte del catálogo builtin actual de typeck ni tienen backends completos. Son roadmap, no APIs disponibles.
15. **Struct/Enum y agregados:** el frontend puede declarar y comprobar Struct/Enum y genéricos, pero Resource SSA C rechaza declaraciones Struct/Enum y ASM también las rechaza en su ruta actual. Layout/Drop parciales no equivalen a codegen integral.
16. **Option/Result:** typeck reconoce variantes, `match`, `unwrap` y propagación `?`; C usa Option en resultados de Map dentro de un subconjunto concreto. No existe soporte general de Option/Result en ambos backends.
17. **String y str:** contrato propietario/vista distinto; el type checker ahora exige identidad nominal exacta y tiene pruebas negativas de incompatibilidad. El descriptor de vista no copia el buffer ni equivale a propiedad. `len()` devuelve hoy `Int`, en contradicción con `UIntPtr`; la unidad normativa se fija en bytes UTF-8. El runtime valida forma física de `lg_str`, no la codificación UTF-8 de datos arbitrarios externos. `to_int` usa `strtoll` y requiere normalizar espacios iniciales entre backends.
18. **ABI y arquitectura:** el codegen ASM actual es x86-64 Linux/System V. Los perfiles de layout de otras arquitecturas no implican que exista codegen/runtime para ellas.

19. **Opción y resultado:** el frontend conoce los tipos suma Option/Result y sus variantes, pero la cobertura de backends es parcial: Option acotado en Map; Result genérico y `String.to_int` no están conectados al backend de producción.
20. **Operadores sin trait:** typeck acepta comparaciones de igualdad/orden tras unificar operandos, sin exigir traits de comparación; el contrato debe exigir operación válida para el tipo y la implementación debe rechazar comparaciones no definidas. Además, `typeck` deja pasar `%` para Float aunque el codegen histórico lo rechaza.
21. **División y resto:** el AST reconoce `/` y `%`, pero Verified scalar IR no define operaciones de división/resto. Los helpers C históricos no son lowering de producción; implementar semántica checked y equivalente en C/ASM.
22. **Métodos desconocidos:** `typeck` devuelve `Dyn` para métodos no registrados de tipos builtin, tipos cualificados y módulos importados. El contrato exige error salvo contrato de módulo/std explícito; cerrar este fallback es una tarea de frontend prioritaria.
23. **Literales:** los enteros se parsean como i64 y floats como f64; los `_` se descartan sin validar su ubicación. No hay sufijos, bases no decimales, exponentes, Char ni cast `as`. Los casos fuera de rango deben fallar léxicamente y las formas mal agrupadas deben rechazarse.

### 10.3 Estado de tareas y certificación

- String raíz dispone de tarea específica completada y pruebas diferenciales C/ASM registradas en `odd/tasks/phase1-string-completion.md`. Esto no certifica todos los métodos String ni agregados propietarios.
- Map tiene T2–T6 completados para el subconjunto documentado; T7 permanece parcial en `odd/tasks/phase-6-map.md`. La suite global conserva el fallo conocido de `Struct Record`; no se debe ocultar ni atribuirlo a soporte Map.
- El punto 1 de Fase 1.1 —identidad de propietarios— sigue en cierre de auditoría. La fase no se declara completa hasta que la verificación Projection, los rechazos de identidad alterada por ambos backends y CI `quality` estén verdes sobre el commit final.
- El estado de cada tipo se comunica con la escala común de cinco etapas: **especificado**, **reconocido por frontend**, **representado/verificado en IR/Resource SSA**, **implementado en backend/runtime** (con target y subconjunto explícitos) y **certificado**. El task log es evidencia histórica de trabajo, no sustituto de pruebas y CI actuales.

## 11. Criterio de completitud por tipo

Un tipo solo puede declararse **especificado** cuando tiene dominio, sintaxis, parámetros/restricciones, operaciones y firmas, reglas de ownership, layout, errores, límites, combinaciones permitidas/prohibidas y ejemplos positivos/negativos.

**Reconocido por frontend** significa que lexer/parser/typeck/checker aceptan y validan la construcción; no prueba que pueda ejecutarse. **Representado y verificado en IR/Resource SSA** significa que el lowering conserva sus operaciones, identidad, ownership, préstamos y destrucción, y que el verificador los valida. **Implementado en backend/runtime** siempre debe indicar el target, ABI y subconjunto concreto que realmente se genera y ejecuta. **Certificado** exige pruebas positivas, negativas y diferenciales cuando correspondan, además de CI observado sobre el commit que se declara certificado.

No saltar etapas ni usar “soportado” sin indicar el nivel alcanzado.

## 12. Decisiones normativas para cerrar el inventario

Esta sección fija nombres y categorías para evitar que el roadmap introduzca semánticas ambiguas. Una decisión de diseño no habilita automáticamente el tipo en v0: cada fila conserva sus gates de frontend, IR, layout, Drop, runtime, backends y certificación.

### 12.1 String y str — decisión aprobada

- **String:** tipo nominal compuesto y propietario; aridad 0. Posee un buffer UTF-8 mutable mediante receptor `mut`, longitud en bytes y capacidad; es responsable de liberar su asignación exactamente una vez. No es `Copy`; una transferencia es movimiento. La duplicación de contenido, cuando se ofrezca, será explícita y fallible si asigna memoria.
- **str:** tipo nominal de vista prestada e inmutable; aridad 0. Representa una referencia más longitud a bytes UTF-8 válidos y está ligada a un préstamo/origen. No reserva, posee, libera ni extiende la vida del buffer. No puede almacenarse en campos de tipos propietarios, contenedores propietarios ni retornarse sin `from`. El descriptor físico podrá copiarse internamente solo como implementación de la misma vista; eso no concede el trait `Copy`, no duplica propiedad ni termina el préstamo.
- **Compatibilidad:** `String` no unifica con `str`; ninguno se convierte implícitamente al otro. Un contexto `read str` puede recibir un préstamo de un `String` solo mediante una coerción de préstamo explícita y comprobada por el frontend/ownership; no es una unificación de tipos ni una conversión propietaria. La conversión de bytes externos a `String` valida UTF-8.
- **Operaciones:** lectura de bytes y consultas puras pueden aceptar `read str`; mutaciones requieren `mut String`; consumo requiere `own String`. Una vista no permite mutación del buffer mientras el préstamo esté activo.
- **Estado:** el type checker deja de unificar los nombres y añade pruebas negativas en ambas direcciones. La coerción de préstamo en argumentos, el modelo de vistas de primera clase y su integración completa en IR/backends siguen siendo gates separados; no declarar resuelto todo el sistema de vistas por eliminar la equivalencia.

### 12.2 Tipos numéricos — inventariados, no todos operativos

- Los nombres canónicos son `Int` (i64), `UInt` (u64), `Int8/16/32/64/128`, `UInt8/16/32/64/128`, `IntPtr`, `UIntPtr`, `Float` (binary64), `Float32` (binary32) y `Float64` (binary64).
- Son tipos escalares primitivos, aridad 0. `IntPtr` y `UIntPtr` dependen del target y se reservan para tamaños, offsets e índices de plataforma; no son sustitutos de enteros de anchura fija.
- Registro, operaciones y disponibilidad son estados diferentes. En el código auditado, el frontend registra solo `Int/UInt`, enteros de 8–64 bits y `Float/Float32/Float64`; `require_numeric` admite únicamente `Int` y `Float`. Los tipos de 128 bits y los pointer-sized siguen sin registro. No se afirma que el resto tenga aritmética ejecutable.
- Antes de ampliar operadores se debe fijar, por operador y tipo: overflow (checked como comportamiento predeterminado; wrapping/saturating solo mediante operación explícita), división por cero, división signed mínima entre -1, resto, shifts/bitwise, negación, comparación, NaN/infinito, redondeo y conversiones. Las conversiones potencialmente fallidas devuelven un resultado tipado; no hay truncamiento, cambio de signo ni promoción implícita.
- Hasta completar esos contratos, las operaciones no definidas se rechazan. C y ASM deben compartir resultados y diagnósticos para cada target.

### 12.3 Vector — nombre reservado sin doble significado

- `List[T]` es el nombre canónico de la secuencia dinámica genérica propietaria del núcleo.
- `Vector[T]` no se aprueba como alias de secuencia dinámica ni como segundo contenedor equivalente a `List[T]`.
- La familia matemática se nombra `VectorN[T]` para vectores de dimensión/rango N; los vectores con unidades o dimensiones físicas se expresan como `Quantity`/tipos geométricos con metadatos dimensionales explícitos. `Vector[T, Dimension]` queda retirado como forma canónica para evitar colisión.
- Cualquier alias futuro debe resolver al mismo tipo canónico antes de typeck y no puede crear overloads por aridad con semánticas distintas.

### 12.4 Array y argumentos constantes

- `Array[T, N]` es un tipo compuesto genérico de almacenamiento contiguo fijo, con dos argumentos: tipo de elemento `T` y longitud constante no negativa `N`. `N` no es un tipo ni se infiere como argumento de tipo.
- `N` debe validarse en compilación, junto con `N * sizeof(T)`, alineamiento y overflow de tamaño para el target. El elemento `T` debe ser almacenable; vistas prestadas no pueden convertirse en elementos propietarios.
- El AST/typeck actual modela `TypeRef.args` como argumentos de tipo y no representa argumentos constantes. Por tanto `Array[T,N]` es diseño especificado, no tipo fuente habilitado. Su implementación requiere una representación diferenciada de argumentos de tipo/constante, evaluación constante restringida, layout, inicialización por elemento, movimiento parcial y Drop recursivo.

### 12.5 Tipos nominales, aliases y nombres de dominio

- **Tipo nominal:** tiene identidad propia, reglas de validación/operaciones y no se intercambia automáticamente con su representación.
- **Alias:** es otro nombre para exactamente el mismo tipo; no crea layout, conversiones, overloads ni implementación de traits independiente.
- Los nombres canónicos de anchura son `Int8`, `UInt8`, `Int16`, `UInt16`, `Int32`, `UInt32`, `Int64`, `UInt64`, `Int128` y `UInt128`. Las grafías `i8/u8/i16/u16/i32/u32/i64/u64/i128/u128` se reservan como posibles alias sintácticos futuros; no son nombres oficiales habilitados hoy.
- `Byte` queda definido como alias exacto de `UInt8`, no como tipo nominal independiente. No puede tener aritmética, layout ni conversiones divergentes.
- `Color` será un tipo nominal de dominio, no un alias ciego de `UInt32`. Su representación física, canales, orden, espacio de color, alfa, conversiones y operaciones deben quedar fijados en un contrato propio antes de habilitarlo.
- `Pixel` será un tipo nominal de dominio distinto de `Color`; representa un elemento de imagen y deberá declarar formato/canales/espacio de color y relación con Color. No se asume que sea un entero empaquetado.
- Los alias y tipos nominales no se habilitan hasta que typeck, layout/ABI, conversiones, operaciones, backends y pruebas correspondan. `Duration`, `Angle` y otros nombres especializados permanecen pendientes de una decisión equivalente.

### 12.6 Ficha obligatoria para cada tipo

Todo tipo del núcleo, biblioteca, dominio o FFI debe tener una ficha normativa con estos campos. Si un campo no aplica, debe decirse expresamente; no puede quedar implícito.

1. **Identidad y propósito:** qué representa y qué valores admite.
2. **Categoría:** primitivo, compuesto, algebraico, genérico, vista, recurso, tipo de biblioteca, nominal o alias.
3. **Aridad y parámetros:** cantidad, clase de argumento (tipo/constante), restricciones y bounds.
4. **Operaciones:** operaciones permitidas, firmas, modos `read/mut/own`, complejidad/costes observables relevantes y operaciones prohibidas.
5. **Memoria:** Copy/Clone, propiedad o vista; identidad, movimientos, préstamos, aliasing, vida útil y Drop.
6. **Composición:** combinaciones permitidas/prohibidas con structs, enums, Option/Result, colecciones, genéricos, async, concurrencia y FFI.
7. **Representación:** layout, tamaño, alineamiento, padding, encoding, ABI y dependencia del target.
8. **Errores y límites:** overflow, límites de índices/tamaños, asignación fallida, valores inválidos, errores de conversión y diagnósticos.
9. **Backends:** estado separado para frontend, IR/Resource SSA, runtime, C y ASM; target y subconjunto exactos.
10. **Certificación:** pruebas positivas, negativas, límites, destrucción/aliasing, diferenciales C/ASM y gates CI requeridos.

Una ficha incompleta marca el tipo como **pendiente de especificación**; un tipo con ficha completa pero sin implementación sigue siendo **especificado/no implementado**. Nunca se infiere certificación por registro o por documentación.
