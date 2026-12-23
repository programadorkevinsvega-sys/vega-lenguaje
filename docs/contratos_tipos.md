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

### 2.1 Identidad, categoría y representación

Los tipos numéricos son escalares primitivos, de aridad cero, sin parámetros, sin propiedad dinámica y sin Drop. Son valores `Copy`; copiar uno no reserva memoria ni transfiere recursos.

| Nombre | Identidad normativa | Representación y dominio |
|---|---|---|
| `Int` | Alias exacto de `Int64` | signed, complemento a dos, 64 bits; `-2^63 .. 2^63-1` |
| `Int8/16/32/64/128` | Tipos nominales por anchura | signed, complemento a dos, N bits; `-2^(N-1) .. 2^(N-1)-1` |
| `UInt` | Alias exacto de `UInt64` | unsigned, 64 bits; `0 .. 2^64-1` |
| `UInt8/16/32/64/128` | Tipos nominales por anchura | unsigned, N bits; `0 .. 2^N-1` |
| `IntPtr` | Entero signed dependiente del target | anchura del puntero del target |
| `UIntPtr` | Entero unsigned dependiente del target | anchura del puntero del target |
| `Float` | Alias exacto de `Float64` | IEEE-754 binary64 |
| `Float32` | Tipo nominal | IEEE-754 binary32 |
| `Float64` | Tipo nominal | IEEE-754 binary64 |

Los alias no crean identidad, layout, overloads ni traits distintos. Deben normalizarse antes de unificación, selección de overload, comprobación de traits y generación de IR. Esta es la identidad normativa; el type checker actual todavía no normaliza todos estos pares y esa diferencia es una brecha, no una semántica alternativa.

Los escalares de anchura fija tienen tamaño N/8 bytes y alineamiento natural definido por el perfil ABI del target, sin padding interno. `IntPtr` y `UIntPtr` toman tamaño y alineamiento del perfil ABI seleccionado. Estos últimos se reservan para tamaños, capacidades, offsets e índices de plataforma; no sustituyen tipos de anchura fija en archivos, protocolos o formatos portables.

### 2.2 Enteros: operaciones y overflow

Para un entero de N bits, el resultado matemático se calcula conceptualmente con precisión suficiente y se comprueba contra el rango del tipo. El comportamiento no puede depender del overflow nativo de C, del procesador ni del nivel de optimización.

- **Overflow predeterminado:** `+`, `-`, `*`, negación signed y toda operación cuyo resultado no quepa producen el fallo definido `Overflow`. No hay wrapping, saturación ni comportamiento indefinido implícitos.
- **División:** `/` trunca hacia cero. Divisor cero produce `DivisionByZero`. En signed, `MIN / -1` produce `Overflow`.
- **Resto:** `%` solo se define para enteros. Divisor cero produce `DivisionByZero`. En signed, el resto conserva el signo del dividendo y satisface `a = (a / b) * b + (a % b)` cuando la división es válida. `MIN % -1` produce cero sin ejecutar una división indefinida.
- **Negación:** solo existe para signed; negar el mínimo produce `Overflow`. La negación aritmética de unsigned no existe.
- **Bitwise:** `&`, `|`, `^` y `~` operan sobre los N bits de la representación en complemento a dos y devuelven el mismo tipo/anchura.
- **Desplazamientos:** `<<` y `>>` exigen un conteo no negativo menor que N; de lo contrario producen `InvalidShift`. `<<` es checked y produce `Overflow` si el resultado matemático no cabe. `>>` es aritmético para signed y lógico para unsigned.
- **Comparaciones:** `==`, `!=`, `<`, `<=`, `>`, `>=` se definen entre valores del mismo tipo entero, después de normalizar aliases, y devuelven `Bool`.
- **Operadores no listados:** se rechazan. No se infiere soporte por analogía ni por la representación física.

No hay promoción implícita entre anchuras o entre signed/unsigned. Los operandos deben tener el mismo tipo concreto tras normalizar aliases. Los literales pueden recibir tipo contextual solo si el valor cabe; esto no convierte variables ya tipadas.

`Overflow`, `DivisionByZero` e `InvalidShift` son fallos definidos, nunca resultados truncados. El mecanismo de ejecución debe respetar Drop: los recursos vivos no pueden liberarse dos veces ni quedar accesibles después de liberar. Hasta que runtime y ambos backends compartan esa ruta, las operaciones afectadas no se consideran certificadas ni se amplía el subconjunto aceptado.

### 2.3 Flotantes: operaciones y precisión

`Float` es alias de `Float64`; `Float32` y `Float64` siguen IEEE-754 binary32 y binary64.

- `+`, `-`, `*` y `/` redondean al formato destino después de cada operación con round-to-nearest, ties-to-even. No se permite precisión intermedia extendida observable ni contracción automática a FMA si cambia el resultado.
- La división por cero sigue IEEE-754: produce infinito con signo o NaN según los operandos; no produce `DivisionByZero`.
- Se conservan finitos, subnormales, infinitos, NaN y ceros con signo. No se permite fast-math ni optimizaciones que asuman que NaN, infinito o cero negativo no existen.
- Las comparaciones siguen IEEE-754: toda comparación ordenada con NaN es falsa; `NaN != NaN`; `NaN == NaN` es falso; `+0.0 == -0.0`. Se permiten comparaciones parciales, pero Float no implementa `Eq`, `Hash` ni `Ord` en v0.
- La negación cambia el signo conforme a IEEE-754.
- `%`, operaciones bitwise y shifts no se definen para Float y deben rechazarse en typeck.
- Overflow/underflow flotante producen los resultados IEEE-754 (infinito, subnormal o cero), no el fallo entero `Overflow`.
- No se promete preservar payloads NaN ni identidad bit a bit de funciones trascendentales no especificadas.

### 2.4 Conversiones numéricas

No hay casts implícitos ni promociones. Toda conversión es explícita y debe declarar si exige exactitud o permite redondeo.

- **Conversión exacta:** solo tiene éxito si el valor es representable exactamente en el destino; en caso contrario devuelve `ConversionError`. Nunca trunca, envuelve, satura ni cambia de signo silenciosamente.
- **Entero a entero:** comprueba el rango del destino.
- **Entero a flotante:** la conversión exacta falla si el valor no es representable exactamente en el formato destino. Una conversión redondeada futura debe ser una operación distinta y declarar su modo de redondeo.
- **Flotante a entero:** solo tiene éxito para valores finitos, integrales y dentro del rango. Fracciones, NaN, infinito y valores fuera de rango producen `ConversionError`.
- **Float64 a Float32:** conversión exacta; falla si hay pérdida de precisión o desbordamiento a infinito. El redondeo explícito será otra operación.
- **Float32 a Float64:** los valores finitos se representan exactamente; NaN/infinitos conservan su clase, sin promesa sobre payload NaN.
- **Signed/unsigned:** no hay reinterpretación de bits ni cambio de signo implícito; la conversión exacta comprueba rango.
- **Pointer-sized:** las conversiones desde/hacia enteros explícitos comprueban rango del target. No son conversiones de punteros ni habilitan aritmética de punteros.

La gramática v0 no habilita `as` ni existe todavía una API general de conversión numérica certificada. La conversión potencialmente fallida debe devolver `Result[Destino, ConversionError]` o el error tipado equivalente aprobado; no se presupone una firma o método antes de implementarlo.

### 2.5 Literales e inferencia

- El literal entero decimal sin sufijo tiene tipo por defecto `Int`; el literal flotante decimal sin sufijo tiene tipo por defecto `Float`.
- Si el literal no cabe en el tipo inferido/contextual, hay diagnóstico en compilación; no se recorta ni cambia de tipo silenciosamente.
- El mínimo signed debe poder expresarse como literal unario negativo aunque su magnitud positiva no quepa en el tipo signed. Lexer/parser deben conservar información suficiente para reconocer `-2^(N-1)`.
- No hay sufijos, literales hexadecimales/binarios/octales ni notación científica habilitados en v0 mientras la gramática no los implemente.
- La inferencia contextual nunca inserta conversiones entre variables tipadas.

### 2.6 Traits, propiedad y composición

Los escalares numéricos son `Copy`, no propietarios y no requieren Drop. `Clone` puede ser identidad de valor. Enteros implementan igualdad y orden. Flotantes tienen comparación parcial, pero no `Eq`, `Hash` ni `Ord`. Pueden ser campos, payloads, parámetros, retornos y elementos de agregados/colecciones si el contenedor exige únicamente traits que el tipo implementa. La composición no cambia anchura, overflow, redondeo ni comparación.

### 2.7 Estado real y brechas

El catálogo builtin registra `Int/UInt`, enteros explícitos de 8 a 64 bits y `Float/Float32/Float64`. `Int128`, `UInt128`, `IntPtr` y `UIntPtr` no están registrados. `require_numeric` admite únicamente `Int` y `Float`; no se debe inferir aritmética para los demás nombres.

Los literales enteros se tokenizan como `i64` y se infieren como `Int`; los decimales se convierten a `f64` y se infieren como `Float`. No hay sufijos, bases no decimales ni cast `as`. La representación actual no expresa directamente la magnitud positiva necesaria para el mínimo signed como literal unario.

Verified scalar IR modela overflow `Checked`; los emisores escalares de producción C y ASM aceptan `Unit`, `Int` y `Bool` dentro del subset documentado en `BACKENDS_C_ASM.md`. El modelo IR también contiene F64, pero C y ASM de producción rechazan Float. Verified scalar IR aún no define división/resto. No existe paridad numérica general C/ASM certificada.

Estas brechas son gates de implementación, no excepciones a la semántica. Hasta cerrarlas, typeck/codegen deben rechazar operaciones y tipos fuera del subconjunto verificado.

### 2.8 Matriz mínima de certificación

Cada fila se prueba para cada anchura implementada y backend/target declarado. C y ASM usan los mismos vectores y comparan resultados, errores y códigos de salida.

| Familia | Pruebas positivas | Pruebas negativas y límites |
|---|---|---|
| `+`, `-`, `*` | cero, uno, negativos, valores interiores y extremos representables | overflow superior/inferior, mínimo negado |
| División/resto | exacta, inexacta, operandos negativos y signo del resto | divisor cero, `MIN / -1`, límites |
| Bitwise | cero, todos unos, bit alto y signo | tipos incompatibles, Float |
| Shifts | conteos 0 y N-1, signed y unsigned | negativo, N o mayor, overflow de `<<` |
| Comparaciones | igualdad, desigualdad y extremos | mezcla de anchuras/signos sin conversión |
| Flotantes | normales, subnormales, ceros con signo, infinitos y NaN | `%`, bitwise, fast-math, conversión inexacta |
| Conversiones | valores exactos y límites válidos | fuera de rango, fracción a entero, NaN/inf, pérdida de precisión |
| Literales | cero, límites y mínimo signed | fuera de rango, sufijos/bases no admitidos |
| Composición | campos, parámetros, retornos y colecciones admitidas | operación no definida o tipo no implementado |

La certificación exige tests de diagnóstico de compilación, ejecución de límites, pruebas diferenciales C/ASM, optimizaciones habilitadas y comprobación de que un fallo numérico no viola Drop/ownership. Un test aislado del helper aritmético no certifica el camino completo del programa.


### 2.9 Ficha normativa de conformidad numérica

Esta ficha consolida los criterios que una implementación debe satisfacer. No añade operadores ni declara soporte de tipos que el frontend o los backends todavía no implementen.

#### A. Representación, identidad y ABI

- Int y UInt tienen exactamente la representación y el dominio de Int64 y UInt64, respectivamente. Float es idéntico a Float64. La normalización de alias ocurre antes de cualquier comprobación semántica.
- Para anchura N, un entero ocupa N/8 bytes. Signed usa complemento a dos; unsigned usa el rango [0, 2^N-1]. No existe padding dentro de un escalar.
- Float32 ocupa 4 bytes IEEE-754 binary32; Float64 ocupa 8 bytes IEEE-754 binary64.
- IntPtr y UIntPtr usan la anchura, tamaño y alineamiento del target ABI seleccionado. Una compilación debe fijar ese perfil; no puede asumir que todos los targets usan 64 bits.
- El orden de bytes de la representación en memoria sigue el ABI del target. No define el orden de bytes de archivos, red o serialización: esos formatos deben fijar endianess y codificación de forma independiente.
- La representación de un valor no autoriza reinterpretar bits entre tipos. Convertir entre signed/unsigned o entre entero y flotante es una conversión semántica comprobada, no un cast de memoria.

#### B. Tabla de operaciones permitidas

| Tipo | Operaciones v0 especificadas | Resultado |
|---|---|---|
| Enteros signed y unsigned del mismo tipo | + - * / % & \| ^ ~ << >> == != < <= > >= | Mismo tipo para aritmética/bitwise; Bool para comparaciones |
| Enteros signed | -x | Mismo tipo; Overflow si x es el mínimo |
| Enteros unsigned | -x | No definida; rechazo estático |
| Float32 / Float64 | + - * / == != < <= > >= y negación | Mismo formato para aritmética; Bool para comparaciones |
| Flotantes | %, &, \|, ^, ~, <<, >> | No definidos; rechazo estático |

No hay promoción usual de C, conversión automática por anchura ni mezcla signed/unsigned. La comparación entre tipos distintos también requiere conversión explícita previa.

#### C. Tabla de conversiones

| Origen → destino | Regla v0 |
|---|---|
| Entero → entero | Exacta si el valor está dentro del rango del destino; si no, ConversionError |
| Signed ↔ unsigned | Comprobación de rango; nunca reinterpretación de bits |
| Entero → Float32/Float64 | Exacta únicamente si el destino representa el valor sin pérdida; si no, ConversionError |
| Float64 → Float32 | Exacta; falla si cambia el valor finito por redondeo o se desborda a infinito |
| Float32 → Float64 | Exacta para valores finitos; NaN/inf conservan su clase, sin garantía de payload NaN |
| Float → entero | Solo si es finito, integral y dentro del rango; cualquier fracción, NaN, infinito o desbordamiento produce ConversionError |
| Entero ↔ IntPtr/UIntPtr | Comprobación contra el rango del target |
| Reinterpretación de bits | No existe como conversión numérica v0 |

Una conversión que redondee, trunque, sature o envuelva no puede reutilizar el nombre ni el contrato de la conversión exacta. Si se aprueba en una versión futura, deberá ser una operación distinta cuyo modo y resultado estén documentados. La sintaxis y API concretas de conversión siguen pendientes; esta tabla no habilita as ni inventa un método de biblioteca.

#### D. Fallos enteros y observabilidad

| Condición | Resultado normativo |
|---|---|
| Resultado de +, - o * fuera del rango | Overflow |
| Negación del mínimo signed | Overflow |
| División por cero | DivisionByZero |
| División signed mínimo / -1 | Overflow |
| Resto signed mínimo % -1 | Cero, sin ejecutar una operación nativa indefinida |
| Conteo de shift negativo o mayor/igual a N | InvalidShift |
| Resultado de shift izquierdo fuera del rango | Overflow |
| Conversión exacta no representable | ConversionError |

Estos nombres identifican las condiciones semánticas, no fijan por sí solos una ABI de excepción, panic o Result. La forma de transportar el fallo al llamador debe ser uniforme y quedar definida por el contrato de ejecución/errores antes de habilitar la operación. Ningún backend puede convertir un fallo en truncamiento, wrapping, saturación o comportamiento indefinido. Si el fallo termina la ejecución, los recursos vivos deben seguir la ruta de destrucción establecida; si se propaga como valor, debe hacerlo con el tipo de error declarado. No se permite que C y ASM elijan mecanismos observables distintos.

#### E. Vectores mínimos de prueba

Los siguientes vectores son obligatorios como mínimo para cada anchura N implementada. MIN y MAX significan los límites del tipo probado.

| Caso | Entrada | Resultado esperado |
|---|---|---|
| Suma ordinaria | 1 + 2 | 3 |
| Resta ordinaria | 2 - 3 | -1 signed; rechazo de operandos incompatibles |
| Multiplicación ordinaria | -3 * 4 | -12 signed |
| Overflow superior signed | MAX + 1 | Overflow |
| Overflow inferior signed | MIN - 1 | Overflow |
| Overflow unsigned | MAX + 1 | Overflow |
| Negación signed límite | -MIN | Overflow |
| División truncada | -7 / 3 | -2 |
| Resto con signo del dividendo | -7 % 3 | -1 |
| División por cero | 1 / 0 | DivisionByZero |
| División signed excepcional | MIN / -1 | Overflow |
| Resto signed excepcional | MIN % -1 | 0, sin división nativa |
| Shift válido | 1 << (N-1) | Resultado exacto si cabe; en signed produce Overflow cuando excede el rango |
| Shift fuera de rango | 1 << N | InvalidShift |
| Conversión entera válida | Valor dentro del rango destino | Mismo valor exacto |
| Conversión entera inválida | Valor fuera del rango destino | ConversionError |
| Float a entero fraccionario | 3.5 → entero | ConversionError |
| Float a entero no finito | NaN/±inf → entero | ConversionError |
| Igualdad de ceros flotantes | +0.0 == -0.0 | true |
| Comparación NaN | NaN == NaN; NaN < 1.0 | false; false |
| División flotante por cero | 1.0 / 0.0 | +inf según IEEE-754 |

Los vectores simbólicos se instancian para cada N (8, 16, 32, 64 y 128) y para el ancho de puntero de cada target declarado. Para unsigned se omiten casos signed y se prueban los límites 0 y 2^N-1. Los tests de Float deben incluir binary32 y binary64 por separado, valores normales, subnormales, extremos, ceros con signo, infinitos y NaN.

#### F. Criterio de certificación y evidencia

Una familia numérica solo puede declararse certificada cuando se aporten conjuntamente:

1. Pruebas de aceptación y rechazo en el frontend para cada operador, tipo y conversión.
2. Pruebas ejecutables de límites y errores, no solo tests unitarios de helpers.
3. Los mismos vectores de entrada para C y ASM, comparando valor, clase de resultado, error y código de salida.
4. Ejecución con optimizaciones desactivadas y activadas, para detectar dependencia de UB o de flags como fast-math.
5. Pruebas por target ABI para IntPtr/UIntPtr, tamaños, alineamientos y paso/retorno de argumentos.
6. Comprobación de que un fallo aritmético no omite, duplica ni adelanta destrucciones de valores vivos.
7. Registro separado de tipos especificados, reconocidos por frontend, representados en IR, ejecutados por cada backend y realmente certificados.

Hasta que exista esa evidencia, el estado correcto es contrato especificado; implementación/certificación parcial según la matriz de estado. La ficha no autoriza ampliar el conjunto aceptado por el compilador.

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


### 3.4 Ficha normativa de representación y propiedad

#### A. Dominio y representación lógica

- String es un valor propietario de una secuencia válida de bytes UTF-8. Su estado lógico comprende longitud en bytes y capacidad en bytes; la capacidad nunca puede ser menor que la longitud.
- str es una vista prestada, inmutable y no propietaria de una región UTF-8 válida. Su estado lógico comprende dirección, longitud en bytes y procedencia del préstamo. No tiene capacidad propia ni responsabilidad de liberar memoria.
- La representación física concreta de String (puntero, longitud, capacidad, discriminador inline/heap, allocator y metadatos de identidad) pertenece al layout verificado del target/runtime. No se fija aquí un número de palabras ni se convierte el registro privado actual de ASM en ABI pública.
- La representación física de str puede reducirse a puntero y longitud en el runtime, pero su procedencia, LoanId, origen y liveness deben conservarse en frontend/IR hasta probar que ningún uso excede el préstamo. La ausencia de metadatos físicos no elimina las obligaciones estáticas.
- La memoria de un String propietario debe proceder de un allocator conocido por el runtime que lo destruye. No se permite liberar con un allocator distinto ni mezclar pares de asignación/liberación.
- El contenido siempre es UTF-8 válido. La longitud, capacidad, índices de byte y offsets de búsqueda se expresan en bytes; no equivalen a cantidad de escalares Unicode ni de grafemas.
- No se promete normalización Unicode. Dos cadenas visualmente iguales con secuencias Unicode distintas siguen siendo secuencias de bytes distintas salvo que una API explícita de normalización se defina en el futuro.

#### B. Propiedad, movimiento y duración de préstamos

- String es no-Copy, propietario y requiere Drop. Asignar o pasar un String por un parámetro own mueve el valor; el origen queda invalidado y no puede leerse, mutarse, clonarse ni destruirse de nuevo.
- clone() es una duplicación explícita: crea un buffer propietario independiente con el mismo contenido. No comparte el buffer ni transfiere la propiedad del original. El fallo de reserva debe ser observable y no puede dejar una mitad de clon publicada.
- str no posee memoria, no ejecuta Drop del buffer y no implementa el trait fuente Copy. Duplicar su descriptor interno no duplica el texto ni extiende la vida útil del préstamo.
- Un préstamo read str desde String mantiene vivo el propietario durante todos los usos de la vista. El préstamo no puede sobrevivir al propietario ni a una ruta de control en la que el propietario sea movido o destruido.
- La vista solo puede originarse desde un propietario o desde otra vista cuyo préstamo pueda represtarse. El retorno de una vista solo se admite mediante una relación from explícita y verificable con un parámetro/origen; no se permite devolver una vista de un local temporal.
- En v0, str no puede almacenarse como campo de un struct, elemento de una colección propietaria ni payload que escape de su origen. Tampoco puede cruzar una suspensión await ni una frontera de hilo salvo que exista un contrato de vida útil y Send explícito aprobado.
- Mientras haya una vista viva, el propietario no puede ejecutar una operación que cambie el buffer, lo reasigne, lo libere o invalide su dirección. Los préstamos mut son exclusivos y no coexisten con préstamos read activos.
- Una concatenación, crecimiento o mutación que pueda realocar el buffer requiere acceso mut exclusivo. No puede ejecutarse mientras exista una vista que dependa del buffer anterior.
- Drop de String libera exactamente una vez el buffer activo. Un valor movido no se destruye en el origen; el nuevo propietario queda responsable. str no libera el buffer en ningún camino.

#### C. Conversión entre propietario y vista

- La coerción de String a str es únicamente un préstamo read contextual, nunca una conversión propietaria ni una copia. Debe crear y registrar un préstamo con origen y duración comprobables.
- Una vista str no se convierte implícitamente a String: materializar un propietario exige una operación explícita que reserve memoria y copie los bytes. Esa operación puede fallar por asignación y debe producir un resultado fallido sin consumir ni invalidar la vista.
- No se fija aún el nombre ni la sintaxis de esa operación explícita. No se habilitan String::from, String::new, to_string ni casts por aparecer como convenciones de otros lenguajes.
- No existe conversión de bytes arbitrarios a String sin validación UTF-8. La validación fallida no publica un propietario parcialmente inicializado.
- La conversión entre String y str no cambia encoding, normaliza Unicode ni modifica los bytes.

### 3.5 Ficha normativa de operaciones y errores

#### A. Operaciones reconocidas actualmente por el frontend

La siguiente lista describe reconocimiento de firmas, no disponibilidad uniforme en todos los backends. Los modos y retornos se mantienen separados del estado de ejecución.

| Receptor | Operación reconocida | Contrato semántico |
|---|---|---|
| String / str | len() | Longitud en bytes UTF-8. El retorno normativo es UIntPtr; el retorno Int que hoy reconoce typeck es una discrepancia pendiente. |
| String / str | is_empty() | Consulta sin consumo ni mutación; true si la longitud en bytes es cero. |
| String / str | to_int() | Parseo a Result[Int, Error]; no modifica ni consume el texto. Gramática exacta, whitespace permitido y clasificación detallada de errores siguen pendientes. |
| String | push(value) | Mutación exclusiva del receptor; añade texto y conserva UTF-8 válido. La firma exacta del tipo de value debe respetar la declaración real del frontend. |
| String | push_str(value) | Mutación exclusiva; añade los bytes de una vista/texto UTF-8 válido sin tomar propiedad de la vista. |
| String | insert(index, value) | Mutación exclusiva; index es un offset en bytes y debe estar en un límite UTF-8. |
| String | truncate(index) | Mutación exclusiva; conserva el prefijo hasta un límite UTF-8 válido y destruye lógicamente el sufijo. |
| String | clear() | Mutación exclusiva; deja longitud cero y conserva un estado propietario válido. |
| String | clone() | Clonación explícita; produce buffer independiente y no consume el original. Su fallo de asignación debe ser atómico. |

La firma actual de len() es Int, aunque la unidad normativa es UIntPtr. La diferencia no se corrige por documentación ni se debe ocultar con un cast implícito. push, push_str, insert y truncate requieren además pruebas de límites UTF-8; que typeck reconozca una llamada no demuestra que el backend tenga lowering para ella.

#### B. Operaciones semánticas permitidas

- Consultar longitud, vacío y contenido no consume ni modifica el propietario.
- La concatenación produce un String propietario nuevo. Ninguna entrada se consume salvo que una firma own explícita así lo declare.
- push_str y la concatenación leen los bytes de la vista durante el préstamo; no almacenan la vista ni retienen un puntero a su origen.
- La igualdad de texto, si se expone como operación, compara secuencias UTF-8 por contenido y no por dirección/capacidad. Su firma y trait deben aprobarse explícitamente antes de considerarse API v0.
- No se define indexación por Int que devuelva un byte como Char. Un byte UTF-8 no es necesariamente un escalar Unicode.
- No se habilitan offsets por grafema ni iteración Unicode implícita. Las futuras APIs deben nombrar la unidad (byte, escalar Unicode o grafema) en firma y documentación.
- Las operaciones que reciben offsets de bytes deben comprobar límites y nunca cortar una secuencia UTF-8 por la mitad.
- No se fijan todavía find, contains, starts_with, ends_with, as_str, remove ni replace como API v0; permanecen propuestas de la sección 3.3.

#### C. Fallos y atomicidad

Las condiciones siguientes son fallos semánticos que deben mapearse a un error tipado o a la política uniforme de terminación del runtime. Los nombres son categorías descriptivas, no nuevas variantes de Error ya disponibles.

| Condición | Requisito |
|---|---|
| Reserva para construcción, crecimiento, concatenación o clonación falla | No publicar resultado parcial; conservar intactos los propietarios de entrada; propagar el error o terminar según política explícita. |
| Bytes externos no son UTF-8 válido | Rechazar antes de crear String; no asumir validez por recibir puntero y longitud. |
| Offset supera longitud | Rechazar sin leer fuera del buffer ni mutar el valor. |
| Offset cae dentro de una secuencia multibyte | Rechazar; no producir texto UTF-8 inválido. |
| Vista usada después de mover/destruir/reasignar su origen | Error estático de lifetime/ownership; nunca diferirlo a un puntero colgante en runtime. |
| Mutación con préstamo incompatible activo | Rechazo estático. |
| Parseo de to_int() inválido o fuera de rango | Err en Result[Int, Error]; no truncar ni envolver. |
| Drop repetido, doble liberación o uso tras move | Violación del verificador; programa rechazado antes de generar código. |

Toda operación que pueda fallar después de reservar memoria debe tener una frontera de publicación clara: o el nuevo estado queda completamente válido y pasa a ser propiedad del receptor, o el estado anterior permanece válido y se liberan únicamente los temporales creados por el intento. No puede perderse, duplicarse ni destruirse prematuramente el buffer original.

La implementación ASM actual termina con código 101 ante fallo de malloc en su ruta de concatenación. Esa observación de implementación no define por sí sola la política normativa de errores recuperables para todas las APIs. La política de runtime debe unificarse antes de certificar equivalencia observable C/ASM.

### 3.6 ABI, FFI y fronteras externas

- String no es un char* C ni una estructura ABI pública por defecto. Pasarlo por valor a una función externa está prohibido salvo que un contrato FFI versionado defina layout, allocator, ownership, transferencia, retorno y destrucción.
- str tampoco equivale automáticamente a const char*: la vista Vega tiene longitud explícita, bytes UTF-8 y lifetime. Una frontera C debe declarar puntero y longitud por separado y el modo read/duración del préstamo.
- Un puntero recibido de C no puede convertirse en String propietario sin definir quién asignó la memoria, qué allocator la libera y cómo se valida UTF-8. Un const char* sin longitud no es suficiente para una vista Vega segura.
- Los datos externos solo pueden exponerse como str tras comprobar puntero, longitud, vida útil y UTF-8 válido. La comprobación actual de puntero/longitud/ownership de lg_str no demuestra validez UTF-8.
- La transferencia de un String a C exige consumir ownership (own) y un procedimiento de devolución/liberación compatible con el allocator declarado. Un préstamo read no autoriza al callee a retener el puntero.
- ASM rechaza FFI en el estado actual. C solo puede admitir las firmas que el manifiesto/contrato FFI verifique; no se infiere seguridad a partir de una declaración externa.

### 3.7 Matriz mínima de certificación para String y str

Los mismos programas/vector de entrada deben ejecutarse en cada backend/target declarado. Una fila no queda certificada por probar solo un helper del runtime.

| Área | Pruebas positivas | Pruebas negativas y de límite |
|---|---|---|
| UTF-8 | ASCII, secuencias multibyte de 2/3/4 bytes, cadena vacía | Secuencias truncadas, continuaciones inválidas, overlong, surrogate y valores fuera del rango Unicode |
| Longitud | Bytes ASCII y multibyte; len coherente con bytes | No confundir bytes con escalares ni grafemas; discrepancia Int/UIntPtr |
| Vista str | Préstamo read desde String, re-préstamo, último uso | Vista tras move/drop/reasignación; retorno de vista local; almacenamiento en campo/colección |
| Exclusividad | Lecturas simultáneas compatibles | Mutación/realloc durante préstamo read; dos préstamos mut incompatibles |
| Moves y Drop | Move entre locales, parámetros own, retornos, ramas y bucles | Uso del origen tras move; doble Drop; fuga; Drop de vista |
| Clonación | Contenido idéntico con buffers independientes | Fallo de reserva; mutación de clon no altera original |
| Mutación | push/push_str/insert/truncate/clear en límites válidos | Índice fuera de rango o dentro de multibyte; fallo de crecimiento; vista viva |
| Concatenación | Vacío, ASCII, Unicode, auto-concatenación según aliasing permitido | Overflow de tamaño, fallo de malloc, entradas parcialmente consumidas |
| Parseo | Enteros válidos según gramática aprobada | Texto inválido, whitespace/signos no aprobados, overflow, vacío |
| FFI | Vista read con longitud y vida útil válidas; ownership explícito | NUL no terminado, puntero nulo/inválido, longitud incoherente, UTF-8 inválido, allocator incompatible |
| Paridad | Mismo valor, bytes, resultado y código de salida en C/ASM | Diferencias de error, liberación, aliasing o salida ante fallos |
| Instrumentación | ASan/UBSan y contabilidad de asignaciones/liberaciones | Fugas, use-after-free, double-free, lecturas fuera de rango |

La certificación debe incluir cadenas vacías, literales UTF-8, concatenación, asignación, reemplazo, movimientos, temporales, parámetros own/read, retornos propietarios entre funciones, ramas, bucles, reasignaciones y fallos de asignación. Debe comprobarse destrucción exactamente una vez y que ningún str libera ni sobrevive a su origen.

Estado de conformidad: String tiene implementación acotada documentada en C y ASM, pero eso no certifica todos los métodos reconocidos por frontend ni toda la semántica FFI/Unicode. str tiene reconocimiento parcial en frontend; la procedencia y liveness completas de préstamos y su integración/certificación de extremo a extremo siguen pendientes. El contrato no amplía el subconjunto aceptado por ningún backend.


### 3.8 Cierre normativo de las brechas de String y str

Esta sección fija el contrato que debe cumplir la implementación futura. No afirma que las obligaciones pendientes ya estén implementadas ni autoriza a ampliar el subconjunto de ningún backend.

#### A. Tipo de retorno de len()

- La firma normativa de `String.len()` y `str.len()` es `len() -> UIntPtr`.
- El resultado cuenta bytes UTF-8, no escalares Unicode ni grafemas. `UIntPtr` tiene la anchura unsigned del puntero del target y no es intercambiable con `Int`.
- El frontend auditado todavía reconoce `Int` y `UIntPtr` aún no está registrado en `src/typeck.rs`. Esto es una discrepancia real de implementación: no se corrige por documentación, no se oculta con un cast y no se considera conformidad.
- La corrección futura requiere registrar y verificar `UIntPtr`, propagar el tipo por firmas, expresiones, IR y backends, y probar targets de distinta anchura. Hasta entonces, la implementación existente conserva su estado observado y esta parte del contrato permanece pendiente.

#### B. Procedencia y duración de cada vista str

- Cada vista derivada de un `String` debe quedar vinculada, en el análisis estático, a su lugar de origen, `OwnerId`, `AllocationId` y `LoanId`, además de su rango de bytes. El descriptor físico de runtime puede contener solo puntero y longitud; esa simplificación no elimina la procedencia exigida en frontend/IR.
- La coerción contextual `String -> str` crea exclusivamente un préstamo `read`; no crea un propietario, no copia el buffer y no transfiere ownership. El re-préstamo de otra vista conserva una cadena verificable hasta el origen propietario.
- La liveness del préstamo se calcula por usos reales y flujo de control. El préstamo termina después de su último uso demostrado en todos los caminos; no se libera solo por salir de un bloque léxico si existe un uso posterior válido.
- La propagación debe cubrir alias locales, re-préstamos, llamadas directas e indirectas y retornos `from`. Las llamadas se verifican contra sus firmas: un parámetro `read str` no puede retener la vista después de retornar. Una declaración externa sin contrato verificable no autoriza a asumir que el puntero no se retiene.
- En un join, el análisis debe conservar las procedencias alternativas de forma path-sensitive o rechazar el caso si no puede demostrar una procedencia y duración válidas. En bucles debe alcanzar un punto fijo; no basta con analizar una sola iteración.
- Ninguna vista puede usarse después de mover, destruir o invalidar su origen. Tampoco puede coexistir con una mutación, reasignación, realocación o liberación incompatible del propietario. La mutación solo se admite cuando no queda ningún préstamo incompatible vivo.
- Se mantienen las restricciones v0: `str` no se almacena en campos, colecciones ni payloads propietarios; no escapa de su origen salvo retorno `from` verificable; no cruza `await` ni hilos sin un contrato específico aprobado.
- Si el verificador no puede probar origen, identidad, liveness y exclusividad en todos los caminos, debe rechazar el programa antes de generar código. Un puntero y una longitud válidos en runtime no sustituyen esta prueba estática.

#### C. Política uniforme de fallos de asignación

- Para las operaciones de `String` v0 cuyas firmas actuales no devuelven `Result`, un fallo de reserva o crecimiento es un fallo fatal de runtime, no un resultado recuperable implícito. La categoría observable común es `StringAllocationFailure`, con código de salida 101 en C y ASM.
- La implementación debe emitir un diagnóstico equivalente en ambos backends. La paridad de diagnóstico/código de salida forma parte de la certificación; la observación actual de ASM no demuestra que C ya cumpla este contrato.
- Construcción, clonación, concatenación y crecimiento deben mantener una frontera de publicación atómica: ante fallo no se publica un valor parcial, no se pierde ni se consume el propietario de entrada y se liberan los temporales reservados por el intento. En una mutación, el estado previo del String debe permanecer válido hasta que el nuevo buffer esté completamente preparado.
- El overflow al calcular tamaño o capacidad se detecta antes de reservar o escribir; nunca se permite wraparound ni una reserva menor que la requerida.
- Una API futura que quiera informar el fallo de forma recuperable deberá declarar explícitamente un retorno `Result[T, E]` y definir su tipo de error. No se cambia silenciosamente la firma de las operaciones actuales ni se inventan variantes de `Error` por analogía.
- Esta política fija el comportamiento normativo; la uniformidad real de C/ASM, las rutas de limpieza y las pruebas de fallo de asignación siguen siendo trabajo de implementación y certificación.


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

**Backends:** C Resource SSA soporta Option en especializaciones concretas, incluidas `Option[Int]` y payloads propietarios cubiertos por el lowering. ASM soporta Option solo para payloads de su runtime especializado. Esto no constituye lowering universal de Option[T]. C Resource SSA conecta `String.to_int() -> Result[Int, Error]` al helper estricto `lg_str_to_int`; no habilita Result[T,E] general ni está implementado en ASM. La gramática exacta de espacios y la clasificación detallada de errores siguen pendientes según el contrato de `to_int`.

### 4.2 Result[T,E]

**Dominio normativo:** `Ok(value)` contiene exactamente un payload T inicializado; `Err(error)` contiene exactamente un payload E inicializado. Solo el payload de la variante activa está vivo y debe destruirse.

**Operaciones y reglas:**

- `is_ok()` y `is_err()` observan el tag sin consumir Result.
- `unwrap()` consume Result. Ok(v) mueve T; Err(e) descarta/destruye E y produce trap/panic determinista.
- `?` sobre Result[T,E] solo es válido en una función que retorna Result[U,F]. Ok(v) continúa con v; Err(e) se convierte a F mediante una implementación From[E] for F verificada y retorna Err(converted). No hay conversión implícita sin implementación.
- `match` debe cubrir Ok y Err, o incluir un brazo catch-all.
- La destrucción y las transferencias afectan únicamente al payload activo. No se interpreta memoria inactiva de la unión como valor ni se destruye dos veces.

**Frontend actual:** typeck registra Ok/Err, is_ok/is_err, unwrap y `?`; verifica la conversión From requerida por `?` cuando los tipos de error difieren. El checker trata unwrap como consumo. Los atributos/macros `@from` y `@derive(Error)` no deben darse por disponibles solo por aparecer en el diseño.

**Backends:** no hay soporte general de Result[T,E] en los backends de producción para cualquier T/E. C Resource SSA implementa el subconjunto `Result[Int, Error]` requerido por `String.to_int()` y propaga errores compatibles mediante `?`; el resto de combinaciones sigue sujeto a lowering y Drop verificados. La ruta ASM actual no ofrece Result general. La presencia de enums genéricos en el frontend no implica layout, lowering, Drop y codegen integral.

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
| `clone()` | El frontend infiere `Map[K,V]` | Resource SSA representa `MapClone`; C lo baja para especializaciones admitidas. ASM carece de lowering de `MapClone` y debe rechazarlo. Esto no habilita clone universal ni disponibilidad común. |

**Restricciones reales y brechas del compilador:**

- La implementación Resource SSA de C y ASM solo admite claves con implementación verificada para `Int` o `String`. Otras claves se rechazan; no se infiere `Hash`/`Eq` para tipos arbitrarios.
- Los valores admitidos por los emisores son `Int`, `Bool`, `String` y especializaciones recursivas admitidas de `List`/`Map`. La aceptación es por especialización concreta y lowering disponible, no por el mero hecho de que el tipo sea genérico.
- `get`, `keys`, `values` y `clone` generan resultados propietarios mediante clonación. La firma genérica de typeck no expresa actualmente cotas explícitas `K: Clone`/`V: Clone`; antes de ampliar el catálogo debe hacerse que el sistema de traits/monomorfización compruebe las obligaciones de clonación y rechace tipos sin implementación.
- El código de Resource SSA y los backends tienen operaciones explícitas para `get`, `contains_key`, `keys`, `values`, `len`, `is_empty`, `insert`, `remove` y `clear`. Las identidades de clave y valor son independientes; las transferencias, reemplazos y destrucciones se verifican desde Resource SSA.
- El runtime actual usa hashing con semilla y direccionamiento abierto. El almacenamiento de entradas y las proyecciones implementadas conservan el orden de inserción en los casos probados; la especificación pública de Map sigue sin prometer orden de iteración hasta que esa decisión sea normativa.
- Los fallos de reserva del runtime actual siguen la ruta de panic/terminación; no existe todavía una API pública `try_reserve`/`try_insert` con `Result` ni garantía transaccional recuperable.
- C y ASM deben rechazar antes de emitir código toda especialización, operación o contrato Hash/Eq que no puedan verificar y bajar. No existe fallback al AST ni entre backends.

**Operaciones todavía no habilitadas como API común estable:** ASM no implementa `clone`; C lo implementa solo para especializaciones admitidas. `get_mut`, `remove_entry`, `get_cloned`, `keys_cloned`, `values_cloned`, `iter`, `iter_mut`, `into_iter`, `capacity`, `reserve`, `try_reserve`, `try_insert` y `shrink_to_fit` no están disponibles como API general. Algunas podrían derivarse de las operaciones actuales, pero requieren firmas, préstamos, errores y pruebas propios.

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
3. **Map — operaciones explícitas en Resource SSA:** existen `MapRead` para `get`, `contains_key`, `keys`, `values`, `len` e `is_empty`; `MapMutate` para `insert`, `remove` y `clear`; `MapInsert` para literales con IDs distintos de clave y valor; y `MapClone`. Resource SSA conserva estas operaciones, pero la disponibilidad depende del lowering concreto: C implementa clone en sus especializaciones admitidas y ASM lo rechaza.
4. **Map — restricciones y backends:** C y ASM aceptan claves `Int`/`String` y especializaciones de valor `Int`, `Bool`, `String`, `List` y `Map` admitidas recursivamente. Las combinaciones ejecutadas se enumeran en `docs/BACKENDS_C_ASM.md`; no todas las combinaciones del producto cartesiano están certificadas. ASM limita la indexación de listas auxiliares proyectadas a `List[Int]`.
5. **Map — fallos:** el runtime actual no expone `try_reserve` ni `try_insert` como `Result`; los fallos de reserva siguen su ruta de panic/terminación. Una API recuperable requiere definir consumo/devolución de argumentos y atomicidad.
6. **Longitudes:** typeck todavía devuelve `Int` para `String.len`, `List.len` y `Map.len`, mientras la especificación v0 fija `UIntPtr` para longitudes/capacidades/índices. Es una deuda de implementación; corregir typeck, checker, Resource SSA, backends, biblioteca y pruebas de forma coordinada.
7. **List — lectura de elementos:** typeck registra `get(Int) -> Option[T]`, pero no existe vista genérica prestada ni cota Clone para T propietario. La firma no resuelve por sí sola su semántica; mantener el soporte backend en los subconjuntos documentados.
8. **List — soporte real:** C admite `List[Int]`, `List[String]` y algunos elementos struct no genéricos con layout verificado, con operaciones limitadas a lo descrito en `BACKENDS_C_ASM.md`. ASM usa listas auxiliares en Map y solo indexa `List[Int]`; otras listas proyectadas admitidas pueden construirse y destruirse. No afirmar List genérico completo.
9. **Vistas e iteradores:** no existe aún una familia general de referencias/iteradores genéricos para `get_mut`, `iter`, `iter_mut` y operaciones equivalentes. No exponerlas como API estable.
10. **Traits de claves:** aunque `Hash`, `Eq` y `Ord` son nombres de traits reconocidos, el frontend no aplica todavía cotas intrínsecas generales de Map/Set/SortedMap. Los backends aplican restricciones concretas y rechazan claves fuera de su implementación verificada.
11. **Métodos no declarados:** no permitir que la resolución a `Dyn` de métodos desconocidos se interprete como una API válida. Debe producirse diagnóstico o resolverse mediante firma estándar/contrato explícito.

### 10.2 Tipos, escalares y backend

12. **Anchuras numéricas:** el catálogo aprobado documenta `Int128`, `UInt128`, `IntPtr` y `UIntPtr`, pero no están todos en `BUILTIN_TYPES` de typeck. Los nombres de 128 bits y punteros no deben presentarse como aceptados por el compilador actual.
13. **Float y Char:** typeck reconoce nombres `Float32`, `Float64` y `Char`, pero `require_numeric` solo admite `Int` y `Float`; no hay literal Char. La IR escalar modela F64, pero C y ASM de producción rechazan Float. No afirmar codegen de producción para Float.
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

### 12.2 Tipos numéricos — contrato completo

La especificación normativa de escalares numéricos está en las secciones **2.1–2.8**. Esa sección es la autoridad para identidad, rango, overflow, división/resto, bitwise, shifts, IEEE-754, conversiones, literales, composición y certificación.

- `Int = Int64`, `UInt = UInt64` y `Float = Float64` son alias exactos, no tipos con semántica duplicada.
- Los enteros de anchura fija y los flotantes tienen aridad cero. `IntPtr/UIntPtr` dependen del perfil ABI del target.
- El contrato define enteros checked; flotantes IEEE-754; conversiones explícitas y exactas por defecto; ausencia de promoción implícita.
- En el código auditado, `require_numeric` acepta únicamente `Int` y `Float`. Los otros nombres registrados no reciben automáticamente operadores. `Int128/UInt128/IntPtr/UIntPtr` aún no están registrados.
- La normalización de los alias `Int/Int64`, `UInt/UInt64` y `Float/Float64` no está completa en typeck. No se debe tratar esa discrepancia como una decisión semántica alternativa.
- Las operaciones fuera del subconjunto verificado deben rechazarse. No se amplía el frontend antes de implementar lowering común, runtime y backends con las mismas pruebas de límites.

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

---

## 13. Cierre documental integral de las ocho familias de tipos

Esta sección consolida las reglas normativas comunes y las brechas que deben cerrarse por familia. Complementa las fichas anteriores; no convierte una capacidad planificada en sintaxis, frontend, IR, runtime o backend implementado. Cuando una decisión de representación o API aún no está aprobada, se fija el comportamiento seguro obligatorio y se identifica el punto pendiente, sin inventar una firma para aparentar completitud.

### 13.1 Tipos algebraicos: Option, Result, Struct y Enum

Option[T] tiene exactamente dos estados: None sin payload y Some(T) con un payload inicializado. Result[T,E] tiene Ok(T) o Err(E), con un único payload inicializado en la variante activa. Struct es un producto de campos tipados con estado de inicialización independiente. Enum es una suma discriminada cerrada: exactamente una variante está activa. No puede observarse un tag cuyo payload esté parcialmente inicializado o destruido.

La construcción publica el valor solo cuando todos los campos requeridos están inicializados. Si falla, destruye exactamente los subvalores inicializados, en orden inverso de inicialización. Los movimientos parciales de Struct invalidan solo el campo movido; la reinicialización restaura ese campo. Un movimiento desde Enum debe preservar la coherencia del discriminante; si no puede dejar un Enum válido, consume el agregado completo o se rechaza. Drop visita solo campos inicializados y payloads de la variante activa, exactamente una vez.

Las consultas de tag no consumen el valor. Una extracción propietaria mueve el payload; nunca lo copia implícitamente. Una extracción prestada exige una firma de préstamo y una vida útil ligada al origen. unwrap consume cuando devuelve un payload propietario; el caso inválido produce un fallo determinista después de ejecutar los Drop pendientes. match es exhaustivo sobre las variantes conocidas. ? propaga Option a Option y Result a Result; la conversión de error requiere From[E] for F verificable y no puede descartar un error propietario sin destruirlo.

El layout de Struct, Enum, Option y Result pertenece al perfil de target: tamaño, alineamiento, offsets, padding, discriminante y representación de variantes. No se promete optimización de nicho. Cualquier optimización debe preservar validez y ABI. Cambiar un layout exportado es un cambio de ABI. Criterio de cierre: construcción parcial, extracción, movimiento/reinicialización, exhaustividad, propagación, payloads anidados y Drop exacto, con positivos y negativos. El soporte parcial de Option en especializaciones concretas no es soporte universal; Result general requiere lowering, layout, errores y Drop verificables.

### 13.2 Agregados y vistas: Array, Tuple, Slice y Range

Array[T,N] tiene N constante no negativo. Array[T,0] es válido, contiene cero elementos y no admite indexación. El almacenamiento lógico es contiguo y el cálculo N * size_of(T), alineamiento y offsets debe comprobar overflow para el target. Cada elemento tiene estado de inicialización independiente; construcción parcial, movimientos y Drop afectan solo a elementos inicializados. Repetir un valor no-Copy no duplica propiedad: exige Copy, Clone explícito o valores independientes. La indexación comprueba 0 <= i < N salvo prueba estática suficiente. get debe declarar si copia, presta o mueve; el receptor read no implica por sí mismo un préstamo.

Tuple[T1,...,Tn] tiene aridad fija y ordenada. Su layout sigue las reglas verificadas de Struct. Destructurar por valor mueve cada componente una vez; destructurar por préstamo requiere préstamo explícito. Copy, Clone, Eq, Hash y Ord solo se derivan si todos los componentes satisfacen el contrato semántico correspondiente.

Slice[T] es una vista no propietaria sobre una región válida: no reserva, libera ni prolonga la vida del almacenamiento. Conserva origen, rango, longitud, mutabilidad y préstamo. El descriptor físico no concede Copy a la API fuente. El rango debe satisfacer start <= end <= source_len y todos los cálculos de offsets/tamaños deben comprobar overflow. Una vista read impide mutaciones incompatibles; una vista mut exige exclusividad. Reallocation, reemplazo, movimiento, Drop o mutación estructural que invalide el buffer termina la vista y el uso posterior se rechaza. Las vistas no se almacenan en campos propietarios ni cruzan suspensión async/hilos sin contrato explícito.

Range describe límites, no posee una colección. Debe distinguir extremos inclusivos/exclusivos, step y dirección; step cero se rechaza. La iteración define terminación, overflow del siguiente elemento y rangos vacíos/descendentes. Criterio de cierre: N=0, tamaños máximos, overflow, layout, inicialización parcial, Drop, slices anidados, invalidación, rangos vacíos y límites.

### 13.3 Colecciones dinámicas y estructuras asociativas

Toda colección propietaria posee su almacenamiento y los elementos aceptados mediante own. Las consultas read no transfieren propiedad; las mutaciones requieren mut exclusivo; las extracciones mueven o destruyen, nunca duplican silenciosamente. Cada tipo debe definir longitud, capacidad, crecimiento, complejidad, orden, duplicados, igualdad/hash/comparador, invalidación de iteradores/vistas, asignación y garantía ante fallos. Si no se declara garantía fuerte o básica por operación, no se presupone ninguna. iter presta lectura, iter_mut presta acceso mutable exclusivo e into_iter consume y transfiere elementos. Ningún iterador sobrevive al contenedor ni a una mutación invalidante.

List mantiene orden de inserción; Deque permite operaciones en ambos extremos y no promete contigüidad total. push/insert consumen; pop/remove devuelven el elemento movido; clear destruye cada elemento vivo. get no puede devolver T propietario mediante copia implícita. Hasta que se elija y compruebe una firma con Clone explícito o una vista ligada al contenedor, las lecturas ambiguas de T no-Copy se rechazan.

Map y Set hash requieren Hash + Eq coherentes y estables; igualdad debe implicar el mismo hash. No se muta una clave almacenada de modo que cambie su hash/equivalencia. Colisiones y rehash conservan todas las asociaciones y la propiedad. Map no garantiza orden; Set no conserva duplicados y debe definir el destino del elemento rechazado. get debe declarar Clone explícito o préstamo ligado al mapa; Option[V] por sí solo no resuelve V no-Copy. remove mueve el valor y destruye la clave según contrato. insert debe definir reemplazo y Drop del contenido anterior.

SortedMap y SortedSet requieren Ord total, coherente y estable; iteran en ese orden. Stack, Queue, PriorityQueue, RingBuffer, LinkedList, MultiMap, MultiSet, Trie, árboles, grafos e índices siguen siendo biblioteca planificada: antes de habilitarlos deben definir capacidad, orden, vacío/lleno, duplicados, handles, invalidación, asignación, complejidad y Drop. LinkedList permanece fuera de la biblioteca estándar inicial mientras no exista decisión explícita en contrario. Criterio de cierre: colisiones, claves equivalentes, reemplazo, rehash, iteración, mutación estructural, fallos de asignación, valores no-Copy y destrucción anidada.

### 13.4 Propiedad y concurrencia: Box, Shared, Weak, Mutex y Future

Box[T] es un único propietario de una asignación indirecta. Moverlo mueve el handle, no duplica la asignación. into_inner consume Box y transfiere T; Drop destruye T y libera la asignación una vez. La construcción fallida no publica un Box parcial ni deja memoria huérfana.

Shared[T] comparte explícitamente propiedad mediante handles clonables y conteo de referencias; clonar Shared incrementa el contador, no clona T. Weak[T] no mantiene vivo T; upgrade devuelve Option[Shared[T]]. El último Shared destruye T una vez y el bloque de control se libera cuando no quedan referencias fuertes ni débiles. Deben fijarse overflow/underflow, atomicidad, orden de memoria y destrucción concurrente. Shared no concede mutabilidad; los ciclos fuertes pueden impedir liberación y Weak es el mecanismo previsto para enlaces no propietarios. No se promete cycle collection.

Mutex[T] solo permite acceso al contenido mediante un guard que representa préstamo mutable exclusivo. El guard no se copia, no sobrevive al Mutex y libera el lock en toda salida representable. Deben definirse lock/try-lock, poisoning si existe, reentrancia, errores del sistema y cancelación. Send/Sync se verifica estructuralmente; no se deduce del nombre Mutex.

Future[T] exige definir creación, poll/waker, progreso, pinning o regla equivalente de estabilidad, scheduling, reentrada, errores y cancelación. El estado suspendido posee temporales y capturas; cada recurso inicializado se destruye una vez al completar o cancelar. Un préstamo no cruza suspensión salvo que origen, duración, inmovilidad y exclusividad estén representados y verificados. Transferir Future a otro hilo exige que el estado completo y sus capturas satisfagan los traits de transferencia. Drop de Future pendiente es una ruta de cancelación/destrucción, no abandono. Criterio de cierre: contadores concurrentes, Weak upgrade, ciclos, guards en errores, lock fallido, cancelación y Drop en cada suspensión.

### 13.5 Tipos nominales y tipos de dominio

Un tipo nominal tiene identidad propia aunque comparta representación con otro; no se unifica estructuralmente salvo coerción aprobada. Un alias transparente es exactamente el mismo tipo y no crea identidad, layout ni ABI. La declaración debe distinguir explícitamente alias de nominal; no se infiere por capitalización o similitud del nombre.

Byte representa un octeto de 8 bits y no equivale automáticamente a Char. Char representa un escalar Unicode válido, no un byte ni un grafema. Unit tiene un único valor; Never no tiene valores y representa una operación que no retorna normalmente. Ambos requieren reglas de coerción, layout y ABI. Color, Pixel, Duration, Angle e identificadores de dominio deben definir rango/unidad, representación, invariantes, operaciones, conversiones, serialización y ABI antes de habilitarse. Las conversiones nominales requieren constructor o conversión declarada; no se permite reinterpretación de bits ni truncamiento implícito. Traits y operaciones se definen por el dominio, no se heredan indiscriminadamente del tipo subyacente. Criterio de cierre: identidad, alias, conversiones, invariantes, traits, layout y FFI.

### 13.6 Numéricos avanzados y representación binaria

BigInt/BigUInt son de precisión arbitraria pero limitados por recursos. Deben definir signo, normalización, división/resto, shifts, operaciones bitwise, parseo/formato, comparación, límites de memoria y fallos de reserva; su representación interna no es ABI salvo publicación expresa.

Float16, BFloat16 y Float128 deben identificar el formato exacto, no solo 16/128 bits. Deben fijar NaN, infinitos, subnormales, ceros con signo, redondeo de operaciones y conversiones, excepciones observables y comparación. BFloat16 no es IEEE binary16. Float128 no se declara IEEE binary128 sin evidencia de representación y backend.

Decimal32/64/128 define precisión, escala, codificación, redondeo, overflow, underflow y división por cero. BigDecimal define crecimiento y límites de recursos. Rational/BigRational define signo, denominador, normalización por máximo común divisor, división por cero y crecimiento. No se mezclan binario, decimal y racional mediante conversión implícita.

Complex32/64/128 define tipo de componentes, layout, operaciones, división por cero, NaN/infinitos, conjugado, módulo y argumento. No tiene orden total natural: Ord no se deriva. Bit, BitArray, BitSet, BitField, Flags y PackedStruct requieren orden de bits, endianess, tamaño, alineamiento, padding, cruces de palabra, extracción/inserción, extensión de signo, atomicidad y reglas de acceso no alineado. Empaquetado no autoriza lecturas fuera de límites ni aliasing incompatible; layout exportado es ABI. Criterio de cierre: vectores de referencia, precisión/redondeo, casos límite, errores, serialización, layout por target y paridad C/ASM.

### 13.7 Tipos científicos, geométricos y multidimensionales

Quantity[T,Dimension] combina magnitud T con dimensión física comprobada. Las siete dimensiones base SI y exponentes derivados deben tener representación de compilación exacta. Las unidades son escalas de una dimensión, no tipos numéricos independientes. Conversiones requieren factores explícitos y política de precisión/redondeo. Sumar/restar dimensiones incompatibles se rechaza.

Point representa posición; VectorN representa desplazamiento/dirección. No son intercambiables: restar puntos compatibles puede producir vector; sumar puntos no se habilita por defecto. Angle define unidad canónica y conversiones. Dimensiones y operaciones validan overflow de metadatos.

Matrix, Tensor y NDArray definen rango, shape, strides, orden de ejes, layout contiguo/no contiguo, tipo de elemento, alineamiento y representación. Producto de dimensiones, offsets y tamaños se valida sin overflow. reshape sin copia solo se admite si layout/strides lo permiten. transpose debe distinguir vista de copia. Broadcasting tiene reglas deterministas por eje. Slicing crea vistas con préstamos ligados al buffer; mutación/reallocation invalida vistas incompatibles. CSR/CSC/COO valida offsets, índices, orden y duplicados. Tensor no implica GPU, SIMD ni autodiff: son capacidades independientes de backend/runtime. Criterio de cierre: dimensiones incompatibles, shape cero, overflow, vistas, reshape/transpose, broadcasting, invariantes sparse y layout.

### 13.8 Tipos funcionales y ejecución asíncrona

La firma de función incluye tipos, modos read/mut/own y retorno; los modos forman parte de la compatibilidad de llamada. Una closure declara capturas por préstamo o movimiento; cada captura conserva identidad y duración. Una captura propietaria se destruye una vez. Una closure que escapa no retiene préstamos locales más allá de su vida; una transferida a otro hilo satisface los traits de transferencia de todas sus capturas. Igualdad/hash de closures no se presupone.

Generadores, iteradores suspendibles y streams no quedan habilitados por la existencia de Future; requieren contrato propio de yield, estado, préstamos, cancelación y Drop. async fn produce Future con estado persistente; las variables vivas a través de suspensión forman parte de ese estado y sus préstamos, movimientos y destructores se verifican en cada transición. Cancelación es ruta de destrucción de primera clase y debe ser segura en cada punto de suspensión. Panic/unwind, errores y cancelación son mecanismos distintos; no se confunden con Result ni se silencian. Reentrada y scheduling requieren contrato explícito. Criterio de cierre: capturas read/mut/own, closures que escapan, transferencia, Future pendiente/completo/cancelado, errores, panic y Drop de estado suspendido.

### 13.9 Composición genérica y conformidad transversal

Toda composición se valida recursivamente. Option[String] y Result[String,E] requieren Drop de variante activa; Array[Option[String],N] requiere N constante e inicialización/Drop por elemento; List[Map[String,V]] transfiere propiedad recursivamente; Map[K,List[V]] requiere Hash+Eq estable en K; Set[T] requiere Hash+Eq; Shared[List[T]] solo comparte explícitamente y sincroniza mutaciones; Mutex[Map[K,V]] solo permite acceso mediante guard; Box[Struct] exige Drop recursivo; Future[Result[T,E]] exige cancelación y Drop verificados; Slice[T] no se almacena en List/Map/Struct propietario; Quantity y Tensor conservan sus reglas dimensionales/shape sin implicar aceleradores.

Si una operación exige trait, préstamo, layout, destructor, runtime o ABI no demostrado para todos sus componentes, se rechaza esa especialización u operación. No se acepta por la mera validez sintáctica del tipo genérico. El inventario separa: (1) decisión de diseño, (2) contrato normativo cerrado, (3) reconocimiento frontend, (4) lowering/verificación IR, (5) implementación por backend/target/runtime y (6) certificación CI sobre commit identificado.

### 13.10 Criterio de cierre de deuda documental

Una familia solo queda documentalmente cerrada cuando su ficha define identidad/aridad, dominio, sintaxis o estado pendiente, representación lógica/física y ABI cuando aplique, operaciones y firmas, conversiones, traits/restricciones, ownership/préstamos/aliasing/lifetimes, inicialización/movimientos parciales, Drop, errores/fallos de recursos, límites/overflow, composición, compatibilidad de backends, pruebas positivas/negativas y estado real observado. Las decisiones no aprobadas permanecen como pendientes con rechazo conservador. Completar una descripción general no cierra una familia ni altera el alcance u orden técnico del PR.
