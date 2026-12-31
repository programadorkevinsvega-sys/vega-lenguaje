# Especificación de diseño de Vega v0

> Documento normativo para el desarrollo. Todo agente debe leerlo antes de modificar lexer, parser, AST, type checker, ownership checker, codegen, runtime, ejemplos o pruebas.
>
> La especificación describe el lenguaje previsto, no afirma que todas sus funciones estén implementadas. Una limitación del compilador actual no cambia por sí sola el diseño.

La decisión transversal aprobada para la etapa posterior al cierre P0 es [Vega Formal Verification](VERIFICACION_FORMAL.md). Su objetivo de semántica está en [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) y su orden de fases en [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). Estos documentos no alteran la gramática v0, no introducen aún `requires`/`ensures` y no reclaman demostraciones que Vega todavía no tiene.

La decisión DX/AX —diagnósticos tutoriales, capacidades consultables y herramientas neutrales para humanos/agentes— se documenta en [EXPERIENCIA_DESARROLLADOR_AGENTES.md](EXPERIENCIA_DESARROLLADOR_AGENTES.md), [DIAGNOSTICOS_Y_EXPLICACIONES.md](DIAGNOSTICOS_Y_EXPLICACIONES.md), [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md) y [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md). Es un diseño futuro: no cambia la sintaxis ni convierte capacidades planificadas en APIs disponibles.

La internacionalización humana de CLI, diagnósticos, plantillas y LSP se documenta en [MISION_I18N_NATIVA_COMPLETA.md](MISION_I18N_NATIVA_COMPLETA.md). Es una decisión aprobada de DX/AX posterior al cierre P0 y no introduce dialectos, cambia la sintaxis ni permite reclamar implementación parcial. Las interfaces MCP, agent-context y los contratos JSON conservan inglés y schemas técnicos inalterados.

La ampliación transversal AI/LSP/MCP, paralelismo/aceleración y Verified Bootstrap está especificada en [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md), [COMPUTACION_PARALELA_VEGA.md](COMPUTACION_PARALELA_VEGA.md), [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md), [VEGA_VERIFIED_BOOTSTRAP.md](VEGA_VERIFIED_BOOTSTRAP.md) y [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md). Son decisiones arquitectónicas futuras; no habilitan sintaxis, API, target o backend aún no implementados.

## 1. Objetivo

Vega busca combinar la seguridad de memoria y ownership de Rust con una sintaxis sencilla y legible, cercana a Python. Se compila a código nativo mediante backends seleccionables de C o ensamblador y está orientado especialmente a backend, APIs y librerías.

La sencillez sintáctica nunca debe debilitar silenciosamente las garantías de tipos, memoria o runtime.

### 1.1 Backends de generación C y ensamblador

El programador puede seleccionar el backend de salida sin cambiar el programa Vega ni sus reglas semánticas:

- `--backend=c`: genera C y utiliza GCC/Clang para construir el ejecutable. Es la opción predeterminada para conservar compatibilidad.
- `--backend=asm`: genera ensamblador nativo para un target/ABI soportado y utiliza su driver de ensamblado/enlace.
- `--emit-c` y `--emit-asm`: imprimen el código generado sin construir el ejecutable.

El frontend, análisis de tipos, contratos y verificador de ownership son comunes y obligatorios. Un backend no puede aceptar una construcción que otro rechaza por razones de seguridad ni modificar la semántica de ownership para facilitar el codegen. Las operaciones sin representación verificada se rechazan explícitamente; no hay fallback automático entre backends.

El backend ASM inicial implementado está limitado a x86-64 Linux/System V/GNU AT&T y a los subconjuntos escalar, String y Map documentados en [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md). No implica que todos los programas aceptados por C puedan compilarse aún a ASM. C consume Resource SSA para String, Result en especializaciones concretas, List y especializaciones concretas de Map; ASM usa la SSA escalar low-level verificada y Resource SSA low-level para String/Map. El bundle verificado comparte la representación de operaciones escalares y Resource; cada backend conserva límites y rechazos propios. `ScalarLowLevelModule.functions` no recibe todavía el lowering fuente general, por lo que esto no declara paridad general C/ASM.

La interoperabilidad `extern "Rust"` es una ruta nativa independiente de Cargo/rustc; no es una variante del backend C ni ASM. No se habilitan programas mixtos C/Rust en esta etapa. C++ tampoco forma parte de estos dos backends.

El self-hosting no forma parte del alcance actual: el compilador continúa implementado en Rust.


## 2. Decisiones fundamentales

| Área | Decisión |
|---|---|
| Variables locales | Inferencia de tipos cuando sea posible |
| Mutabilidad | Inmutable por defecto; mutación explícita |
| Parámetros | Préstamo de solo lectura por defecto |
| Préstamo mutable | Marcador mut |
| Transferencia de propiedad | Marcador own |
| Sistema de tipos | Especificación de tipos definida por Vega, con inferencia local, tipos explícitos y reglas de conversión verificadas. |
| Ownership | Adopta los principios de propietario único para valores no-Copy y movimientos explícitos, siguiendo como referencia fundamental el modelo de Rust. La especificación normativa y sus límites son los de Vega. |
| Préstamos y vidas útiles | Adopta el análisis estático de préstamos y vidas útiles como fundamento, con reglas Vega para inferencia de duración/último uso y verificación de flujo de control. |
| Tipos Copy | Se copian en lugar de moverse |
| Clone | Copia explícita mediante .clone() |
| Ausencia | Option[T], sin null |
| Errores | Result[T, E] explícito, sin excepciones |
| Propagación | Operador ? |
| Tipos compuestos | struct y enum con datos |
| Polimorfismo | Traits sencillos |
| Genéricos | Monomorfización en compilación |
| Compartición | Shared[T] y Weak[T] |
| Concurrencia | Transferencia solo de valores seguros (Send) |
| Reflexión | Sin reflexión en runtime; derivaciones en compilación |



### Relación de Vega con Rust

Vega adopta como fundamento los principios de propiedad única, movimientos, préstamos compartidos y mutables, vidas útiles y destrucción determinista desarrollados y popularizados por Rust. No presenta esos fundamentos como una invención de Vega ni afirma que sean el único modelo posible para lograr seguridad de memoria sin garbage collector.

Vega define su propia especificación normativa sobre esos principios: sintaxis, reglas de tipos y conversiones, contratos de llamadas, inferencia permitida, análisis de flujo, representación intermedia, destrucción y condiciones de aceptación de cada backend. Por tanto, Vega no es una reproducción de Rust ni una implementación automáticamente equivalente a su compilador; tampoco es correcto describir sus fundamentos de ownership como si fueran completamente distintos de Rust.

Las diferencias de diseño que Vega persigue son la experiencia de escritura de alto nivel, la inferencia que sus reglas permitan demostrar, los contratos explícitos para fronteras nativas/FFI y una semántica común verificada para los backends C y ASM. Estas son decisiones y objetivos de diseño, no afirmaciones de superioridad o de capacidades ya certificadas. Cada diferencia solo se considera implementada cuando existe soporte integrado y pruebas de extremo a extremo.

## 3. Sistema de tipos

### 3.1 Tipos

El inventario transversal de tipos, familias, aridades y estado observado está en [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md). Los contratos funcionales por tipo (operaciones, restricciones genéricas, combinaciones, ownership y errores) están en [contratos_tipos.md](contratos_tipos.md); [tipos.md](tipos.md) y [coleciones_estructuras.md](coleciones_estructuras.md) contienen el catálogo y roadmap. Estos documentos distinguen diseño/especificación de implementación y certificación; no habilitan automáticamente APIs fuera del alcance normativo de v0.


### Dos niveles de utilización de tipos

Vega ofrece tipos habituales para escribir la mayoría de los programas con una API sencilla y tipos explícitos para los casos que requieren control preciso de representación, memoria, interoperabilidad o concurrencia. Esta distinción describe la experiencia de uso; no establece una proporción obligatoria de código ni implica que todos los tipos estén ya implementados.

**Tipos habituales:** `Int`, `UInt`, `Float`, `Bool`, `Char`, `String`, `str`, `List[T]`, `Map[K, V]`, `Set[T]`, `Option[T]` y `Result[T, E]`. `Int`, `UInt` y `Float` tienen las representaciones fijas definidas en esta sección. `String` es propietario y `str` es una vista prestada; no son nombres intercambiables.

**Tipos explícitos:** `Int8`…`Int128`, `UInt8`…`UInt128`, `IntPtr`, `UIntPtr`, `Float32`, `Float64`, `Box[T]`, `Shared[T]`, `Weak[T]` y `Mutex[T]`. Se utilizan cuando el programa necesita anchuras exactas, interoperabilidad ABI, almacenamiento indirecto, propiedad compartida explícita o sincronización.

El compilador puede inferir tipos locales y analiza/verifica las reglas de propiedad, movimientos y préstamos. Esa inferencia no introduce silenciosamente `Box`, compartición, conteo de referencias, locks ni asignaciones que cambien la semántica, el coste observable, la identidad, la destrucción o el ABI. `Box[T]` se expresa explícitamente; compartir requiere `Shared[T]`/`Weak[T]`; el acceso sincronizado requiere `Mutex[T]`.

Vega no adopta automáticamente tipos ni semánticas de otros lenguajes por similitud de nombres. En particular, `Rc`, `Arc`, `RefCell` y `RwLock` no forman parte del conjunto aprobado por esta especificación. `Unit` y `Never` son tipos especiales con funciones distintas, documentados junto a los tipos primitivos.

La presencia de un tipo en esta clasificación significa que forma parte del diseño del lenguaje, no que esté soportado en todos los backends. Su soporte solo se declara completo cuando está integrado en typeck, layout, Verified IR/Resource SSA, ownership, Drop, backend y certificación según corresponda.

#### Tipos numéricos y primitivos

La API ordinaria de Vega debe ser sencilla y predecible, sin eliminar el acceso a anchuras exactas ni a detalles de plataforma:

| Tipo Vega | Representación semántica | Regla |
|---|---:|---|
| `Int` | entero con signo de 64 bits | Entero general predeterminado; no cambia entre plataformas. |
| `Int8`, `Int16`, `Int32`, `Int64`, `Int128` | anchura indicada | Enteros con signo explícitos. |
| `UInt` | entero sin signo de 64 bits | Entero sin signo general. |
| `UInt8`, `UInt16`, `UInt32`, `UInt64`, `UInt128` | anchura indicada | Enteros sin signo explícitos. |
| `IntPtr`, `UIntPtr` | anchura del puntero del target | Tipos dependientes de la plataforma para tamaños, offsets y ABI; equivalentes conceptuales a `isize`/`usize`, no sustitutos de `Int`/`UInt`. |
| `Float` | IEEE-754 binary64 | Flotante general predeterminado. |
| `Float32` | IEEE-754 binary32 | Flotante de 32 bits explícito. |
| `Float64` | IEEE-754 binary64 | Nombre explícito equivalente a `Float`. |
| `Bool` | booleano lógico | Representación física definida por el ABI, no asumir que ocupa un byte en todos los ABI. |
| `Char` | valor escalar Unicode | No es un byte UTF-8; debe rechazar valores que no sean escalares Unicode válidos. |
| `Unit` | ausencia de valor útil | Tipo de retorno/valor unitario. |

`Int` siempre es de 64 bits y `Float` siempre es binary64, incluso en targets de 32 bits. Los tipos `IntPtr`/`UIntPtr` sí dependen del target. Los protocolos binarios, formatos persistentes y contratos FFI deben usar anchuras explícitas cuando el formato las requiera; nunca depender del tamaño de un puntero ni del tipo general por accidente.

Los enteros de anchura fija usan overflow checked: una operación cuyo resultado no cabe produce trap/panic determinista. No hay wrapping ni saturación implícitos. La división entera trunca hacia cero y la división/resto por cero o `MIN / -1` falla de forma controlada. `Float`/`Float64` usan IEEE-754 binary64 y `Float32` binary32, con round-to-nearest, ties-to-even; los casos NaN, infinitos, subnormales y ceros con signo conservan las reglas IEEE-754. Estas reglas son independientes de C/ASM.

#### Conversiones numéricas

El contrato normativo completo de conversiones, overflow y redondeo está en [contratos_tipos.md](contratos_tipos.md), secciones 2.1–2.4. En v0 no hay promociones numéricas implícitas; `as` no forma parte de la gramática actual. Una conversión potencialmente no representable debe ser comprobada y devolver `Result`; nunca trunca, envuelve ni cambia de signo silenciosamente. La política de overflow entero es checked con trap/panic determinista, común a C y ASM. Las operaciones flotantes observan IEEE-754 binary32/binary64.

#### Texto, propiedad y vistas

`String` y `str` contienen UTF-8 válido. `len()` cuenta bytes UTF-8 (no escalares Unicode ni grafemas); los offsets y límites de bajo nivel también son bytes. Las APIs por escalar o grafema deben usar nombres/unidades distintos. Una operación de mutación o truncado solo puede cortar en un límite UTF-8 válido. El contrato de bytes y el estado de métodos disponibles se detalla en [contratos_tipos.md](contratos_tipos.md), sección 3.

- Un literal de texto escrito como `"Hola"` es la forma directa de expresar texto en el código. Cuando se materializa como valor `String`, produce un valor propietario con buffer y ciclo de vida propios; el contexto de préstamo puede exponerlo como `str` sin transferir la propiedad.
- `String("Hola")` no se define como constructor especial ni como conversión implícita del lenguaje: la sintaxis de llamada ordinaria no debe confundirse con una operación de construcción de `String`. No se prescribe una API `String::from`/`String::new` hasta que sus firmas y soporte estén definidos explícitamente en la biblioteca estándar.
- `String` es texto propietario, dueño de su buffer y responsable de su destrucción exactamente una vez.
- `str` es una vista prestada e inmutable sobre texto existente; no posee ni libera el buffer.
- Una vista `str` conserva su préstamo hasta el último uso comprobable y no puede escapar de su origen salvo mediante la regla explícita `from`.
- No usar `Str` como nombre alternativo de `String`: se mantienen diferenciados el propietario `String` y la vista `str`.

#### Tipos compuestos y colecciones previstos

- `List[T]`: colección dinámica secuencial, equivalente conceptual a un vector.
- `Map[K, V]`: mapa hash sin orden garantizado.
- `Set[T]`: conjunto hash sin orden garantizado.
- `SortedMap[K, V]` y `SortedSet[T]`: variantes con orden definido.
- `Deque[T]`: cola doble.
- No se incorpora `LinkedList` a la biblioteca estándar inicial; solo se reconsiderará con un caso de uso y evidencia de que aporta ventajas.
- `Option[T]` y `Result[T, E]` son los mecanismos explícitos de ausencia y error.
- Arrays, slices, structs, enums, tuplas y genéricos conservan sus reglas de tipo, layout, préstamo y propiedad; su presencia en esta lista de diseño no declara que todos estén implementados.

#### Memoria, compartición y concurrencia

- Los valores no-`Copy` tienen un único propietario y se transfieren mediante movimientos; duplicar un valor requiere `.clone()` cuando el tipo implementa esa operación.
- `Box[T]` expresa propiedad única con almacenamiento indirecto. El compilador puede elegir almacenamiento físico cuando la semántica observable no cambia, pero no puede introducir heap allocation o boxing silencioso que altere coste, identidad, destrucción o ABI.
- `Shared[T]` y `Weak[T]` son los mecanismos explícitos de propiedad compartida ya elegidos para Vega. Crear un segundo dueño mediante una asignación/movimiento ordinario es error; compartir requiere construir/obtener un `Shared[T]` explícito y clonar el handle conforme a sus reglas.
- No inferir `Rc`/`Arc` ni introducir conteo de referencias silenciosamente. El programador debe poder ver dónde cambia la semántica de propiedad.
- `Mutex[T]` proporciona acceso mutable sincronizado mediante guards con duración verificada. Cualquier otro mecanismo de interior mutability o sincronización requiere una decisión explícita de diseño; no importar automáticamente la semántica de `Cell`, `RefCell` o `RwLock` de Rust.
- Las abstracciones de concurrencia deben satisfacer las reglas Vega de transferencia segura, aliasing, exclusividad y ausencia de data races.

#### Tipos de las APIs estándar y FFI

- Las APIs estándar usan tipos generales solo cuando el dominio también es general. No forzar `Int` para todos los tamaños, longitudes, índices o códigos externos.
- Longitudes, capacidades e índices de colecciones usan `UIntPtr`; tamaños de archivo usan `UInt64` cuando el contrato del sistema los define así; códigos de protocolo usan la anchura especificada por ese protocolo (por ejemplo, un status HTTP puede exponerse como `UInt16` si esa es la firma elegida).
- Los contadores y cantidades ordinarias pueden usar `Int` cuando el dominio sea realmente un entero general.
- FFI debe mapear cada tipo C según el target y ABI seleccionados. Tipos como `c_long` no tienen una anchura universal: el compilador resuelve el mapeo del perfil ABI concreto y lo registra/verifica en el manifiesto. No hacer que el usuario dependa de una suposición Linux/Windows.
- Los contratos FFI nunca debilitan ownership, préstamos, exclusividad ni destrucción; los tipos o perfiles no demostrados se rechazan.

Las firmas de funciones y los campos de structs llevan tipos explícitos. Los tipos locales pueden inferirse. La especificación describe el contrato previsto. El estado de cada capacidad se comunica con la escala común del repositorio: **especificado**, **reconocido por frontend**, **representado y verificado en IR/Resource SSA**, **implementado en backend/runtime** (con target y subconjunto explícitos) y **certificado** mediante pruebas positivas/negativas, diferenciales cuando correspondan y CI observado.

### 3.2 Structs, enums y match

Los structs agrupan campos tipados con estado de inicialización independiente; un movimiento parcial invalida solo el campo movido y su reasignación lo reinicializa. Los enums son sumas discriminadas cerradas: solo la variante activa y su payload están inicializados. Los constructores deben inicializar todos los campos requeridos y limpiar los campos ya inicializados si la construcción falla. Drop destruye exactamente los campos o payloads vivos, una sola vez y en orden inverso de inicialización.

Los match deben ser exhaustivos: todas las variantes de un enum conocido, o un catch-all; para Bool, true y false, o catch-all. Extraer un payload propietario lo mueve; no se permite copia implícita. Layout, discriminante, padding y alineamiento se resuelven mediante el perfil de target verificado. La cobertura actual de frontend no implica codegen de producción para Struct/Enum; véase [contratos_tipos.md](contratos_tipos.md), secciones 4 y 5.

### 3.3 Funciones, métodos y self

Los métodos se declaran mediante impl. self sigue los mismos modos que cualquier parámetro:
- self: préstamo de lectura.
- mut self: préstamo mutable.
- own self: toma de propiedad.

### 3.4 Traits y genéricos

Los traits de v0 son sencillos: declaran funciones requeridas y pueden permitir cuerpos por defecto. No hay herencia entre traits ni tipos asociados complejos en el núcleo inicial. Los genéricos pueden tener límites de traits y se compilan por monomorfización, sin coste de despacho dinámico por sí mismo.

### 3.5 Traits especiales y derivaciones

- Copy permite copiar implícitamente valores que cumplen sus reglas.
- Clone permite duplicación explícita.
- Send indica que un valor puede transferirse de forma segura a otro hilo.
- La derivación automática solo es válida si todos los campos y las invariantes del tipo lo permiten.
- Se prevén atributos como @derive(Json, Eq, Clone), resueltos en compilación y sin reflexión en runtime.

### 3.6 Errores

La decisión normativa es `Result[T, E]` explícito, no un tipo de error global implícito. `Ok(T)` y `Err(E)` son variantes exclusivas; solo el payload activo está inicializado y se destruye. `?` propaga `Err` mediante `From` verificado, y `unwrap()` consume el resultado y produce trap/panic si es Err. `Option[T]` usa `Some(T)`/`None`; `?` propaga None solo desde funciones que retornan Option y unwrap sobre None produce trap/panic. Se prevén estas ayudas:
1. Alias de tipos, por ejemplo un Result especializado para un módulo.
2. Conversión mediante From[Origen].
3. El operador ? propaga errores y puede convertirlos mediante From.
4. @derive(Error) genera comportamiento repetitivo, como describir errores.
5. @from genera implementaciones From.

Estas ayudas solo se consideran implementadas cuando parser, type checker, codegen/runtime y pruebas las soporten de extremo a extremo. La gramática inicial no formaliza todavía todos los alias y atributos.

## 4. Ownership y préstamos

### 4.1 Un dueño por valor

Cada valor no-Copy tiene un único dueño. Asignarlo a otra variable o pasarlo como propiedad lo mueve. Los tipos Copy se copian; Clone se invoca explícitamente.

### 4.2 Modos de parámetros

- Sin marcador: préstamo de solo lectura.
- mut: préstamo mutable exclusivo.
- own: transferencia de propiedad al callee.

El llamador marca explícitamente el argumento mutable, por ejemplo renombrar(mut usuario, "Ana").

Un parámetro prestado no puede moverse ni pasarse como own. No puede guardarse en un struct, retornarse ni capturarse en async/hilos, salvo la regla explícita de vistas retornadas con from. No se puede extraer/mover un campo no-Copy de un valor prestado; se debe clonar explícitamente si procede.

Se permiten múltiples préstamos de lectura. Un préstamo mutable es exclusivo. El checker debe rechazar aliasing mutable incompatible, incluso si aparece mediante varios argumentos de una misma llamada.

### 4.3 Vistas de segunda clase

Estado del verificador: las firmas que retornan `str` o `Slice[T]` deben declarar `from` con un parámetro de origen. Una variable local inicializada con una llamada así conserva un préstamo compartido de ese argumento hasta el último uso comprobable. Las asignaciones a esa variable dentro de ramas conservan la unión de todos los orígenes posibles. Las firmas de funciones declaradas se conservan cuando se asignan a alias locales y se aplican también en la llamada indirecta. Las llamadas a variables función sin firma de ownership conocida se rechazan; no se asume que sus argumentos sean solo de lectura. La sintaxis de Vega no cambia.

Se prevén vistas como str y Slice[T]:
- Pueden usarse como variables locales.
- Congelan el origen mientras la vista siga viva.
- El préstamo termina en el último uso comprobable de la vista.
- No pueden almacenarse en structs o Shared, ni capturarse en async/hilos.
- No pueden devolverse, salvo mediante from.

Ejemplo conceptual: crear p como una vista de texto, usar p y luego modificar texto es válido si p ya no vuelve a usarse. Modificar texto antes del último uso de p es un error.

Para retornar una vista se permite indicar su origen: una función puede devolver str from s. Con un único parámetro compatible, la dependencia puede inferirse; con varios parámetros debe indicarse from. Esta es la única anotación de lifetime prevista para el diseño normal.

### 4.4 Análisis de flujo

El verificador de ownership debe analizar cada función mediante un grafo de flujo (CFG):

1. Representar secuencias, ramas, match y bucles.
2. Mantener estado por variable y por proyección de campo: viva, movida o posiblemente movida. Mover `p.a` no mueve `p.b`; leer el struct completo después de un movimiento parcial se rechaza.
3. Rechazar lecturas del campo movido, de sus subcampos y del struct completo mientras quede algún campo movido. Los campos hermanos no afectados siguen disponibles.
4. Permitir reinicializar un campo movido mediante asignación, solo si el binding es mutable y ningún campo contenedor fue movido. La reinicialización restaura únicamente ese campo y sus subcampos.
5. No permitir extraer/mover campos no-Copy de un parámetro prestado; se requiere propiedad `own` o una clonación explícita.
6. Liberar al salir del alcance solo valores y campos inicializados que pertenezcan al alcance. El backend debe neutralizar el almacenamiento del campo transferido para que el destructor del struct no lo libere una segunda vez.
7. Unir los estados de cada campo entre ramas; si solo algunas ramas mueven un campo, ese campo queda posiblemente movido, sin invalidar campos hermanos.
8. Analizar bucles hasta estabilizar el estado. No permitir mover en un bucle un campo externo que se necesite en otra iteración, salvo reinicialización correcta.
9. En cada llamada, comprobar aliasing y exclusividad entre todos los argumentos.

No aceptar programas inseguros solo porque un caso todavía no esté cubierto por el checker.

### 4.5 Contrato obligatorio para cada llamada

Toda llamada debe resolverse a una firma declarada en el programa o a un contrato integrado explícito y verificable.

- La firma determina aridad, tipos y modo de cada parámetro: lectura, préstamo mutable o transferencia `own`.
- El modo del receptor de un método también forma parte del contrato.
- Una llamada a función, método, valor invocable o módulo externo sin firma verificable es un error de ownership.
- Está prohibido asumir que un argumento es de solo lectura por no conocer la firma. La llamada no se acepta aunque los argumentos sean variables prestadas o parezcan inofensivos.
- Los contratos integrados de la biblioteca estándar son una lista explícita y revisable del compilador. Un método que no figure en ella no hereda el contrato de otro método por compartir nombre.
- Los imports externos y los tipos opacos no adquieren un contrato por estar importados ni porque el type checker represente su tipo como `dyn`. Deben aportar declaraciones externas con firma y modos de ownership antes de poder llamarse.

### 4.6 Contratos de módulos externos

La sintaxis `extern modulo:` declara el contrato confiable de un módulo que también debe aparecer mediante `import modulo`.

```vega
import db

extern db:
    type Conn
    type Row:
        id: Int
        name: String
    fn connect(url: String) -> Result[db.Conn, Error]
    fn query(self: mut db.Conn, sql: String) -> Result[db.Row, Error]
```

Reglas obligatorias:

- Cada tipo externo usado en una firma o en el programa debe declararse en el bloque del módulo. Se escribe cualificado, por ejemplo `db.Conn`.
- `type Nombre` declara un tipo opaco con propiedad única administrada por la frontera externa. `type Nombre:` declara además los campos cuyo tipo conoce el frontend; no convierte el tipo en construible por el programa.
- Cada función externa lleva parámetros tipados y un tipo de retorno explícito con `->`. No tiene cuerpo.
- Un método externo declara su receptor como primer parámetro tipado: `self: db.Conn`, `self: mut db.Conn` o `self: own db.Conn`. El receptor debe ser un tipo declarado por ese mismo módulo.
- Los demás parámetros usan la sintaxis habitual: `valor: Tipo`, `valor: mut Tipo` o `valor: own Tipo`. Omitir el modo significa préstamo de solo lectura.
- Se rechazan receptores duplicados, receptores que no sean el primer parámetro, funciones duplicadas y llamadas a funciones/métodos no declarados. No hay sobrecarga externa por nombre.
- El type checker usa las mismas firmas para aridad, tipos, genéricos y retorno. El checker de ownership usa sus modos de parámetros y receptor; no mantiene una segunda tabla de firmas supuestas.
- Una declaración `extern` es una frontera de confianza: el compilador verifica el cumplimiento del llamador, pero no puede demostrar que la biblioteca binaria respete lo declarado. El autor del contrato debe auditar que la implementación externa no retenga préstamos, no libere valores prestados y respete los modos `mut`/`own`.
- El backend C genera llamadas para contratos externos síncronos. Conserva los modos del frontend: escalares y handles opacos `read` se pasan por valor como `const`; `read String` se proyecta a `lg_str_view` (solo puntero constante y longitud, sin ownership); `mut` usa puntero solo en tipos sin recursos embebidos y handles opacos; `own` pasa el valor propietario con transferencia previa de la bandera de dueño. `mut String` y `read`/`mut` de registros con recursos embebidos se rechazan ya en el verificador de tipos y se vuelven a validar en codegen; los genéricos se comprueban al especializar su tipo concreto. No se aceptan hasta existir vistas ABI recursivas seguras.
- Los tipos opacos se representan como wrappers `void *` con destructor obligatorio `vega_<módulo>_<tipo>_drop(void *)`. Los tipos externos con campos se pasan por valor con layout emitido en la cabecera ABI; sus campos propietarios se liberan recursivamente.
- Los símbolos siguen `vega_<módulo>_<función>` y `vega_<módulo>_<tipo>_<método>`. `--emit-ffi-header` emite la cabecera exacta del programa y `--link-arg` permite proporcionar fuentes, objetos o bibliotecas al enlazador.
- Los handles opacos no son clonables. La biblioteca externa asume ownership únicamente para parámetros `own`; los préstamos `read`/ `mut` no pueden almacenarse ni liberarse después de retornar. El destructor del wrapper pone el puntero en null tras liberar.
- El backend implementado del ABI C (versión 2) es síncrono. Las declaraciones externas `async` siguen siendo válidas para el frontend, pero el backend las rechaza explícitamente; no se simula `await` mediante una llamada síncrona. Los métodos externos genéricos y callbacks C de valores función también están fuera del backend actual.
- `api.lang` sigue validándose en el frontend, pero no compila como binario porque contiene funciones/await async y un callback de función que aún no tienen codegen C. La limitación no afecta a los contratos síncronos FFI que sí admite el backend.
- La implementación C es una frontera de confianza: el compilador no puede probar que un binario externo respete el ABI o los contratos de préstamo/ownership. La especificación completa de la representación, los símbolos y los ejemplos de enlace está en [FFI_C_ABI.md](FFI_C_ABI.md).

No se permite inferir contratos a partir del nombre de una función, de un import o del tipo dinámico de una expresión.

### 4.7 Reglas no negociables de interoperabilidad C, Rust y C++

La interoperabilidad nativa debe preservar completamente la semántica y las garantías de Vega; cada ABI se adapta a Vega, nunca al revés. Estas reglas son normativas para parser, checker, codegen, ABI, runtime, puentes generados, adaptadores y CI. La arquitectura y los requisitos específicos de cada backend están definidos en [FFI_ABI.md](FFI_ABI.md); las reglas comunes obligatorias están en [REGLAS_FFI_C.md](REGLAS_FFI_C.md).

- Una declaración `extern` de C, Rust o C++ es una frontera de confianza: el checker valida al llamador, pero no prueba que la biblioteca binaria ni su puente respeten el contrato. Cada implementación debe revisarse. Una biblioteca nativa no confiable requiere aislamiento de proceso; FFI dentro del mismo proceso no es una sandbox.
- Ninguna llamada externa puede relajar las reglas de tipos, ownership, préstamos, movimientos, exclusividad, mutabilidad, límites o liberación de Vega. Si falta un contrato o una representación segura, se rechaza la combinación; nunca se asume.
- `read` es un préstamo temporal de solo lectura: la biblioteca externa no puede modificar, liberar, retener, almacenar ni usar el préstamo después del retorno. La representación ABI de una vista debe omitir indicadores/metadatos de ownership. En C, un `const` superficial no demuestra que el préstamo no escape; Rust y C++ deben imponer el mismo alcance mediante sus puentes y contratos.
- `mut` es exclusivo y temporal; no transfiere ownership. La representación debe preservar las invariantes y el destructor del valor. Si no es demostrable, se rechaza.
- `own` transfiere un único dueño. Asignador, destructor y comportamiento en todos los caminos de retorno/error deben estar definidos; no se permiten dobles liberaciones, fugas por contrato ambiguo ni mezcla de asignadores.
- Retornos, handles opacos, registros con recursos y punteros deben definir layout, validez, nulabilidad, alineación, vida útil, longitud/capacidad, ownership y destructor. No se exponen layouts privados del runtime.
- `read String` requiere una vista no propietaria (por ejemplo `lg_str_view` con puntero constante y longitud, sin `heap`). Los registros prestados deben respetar la misma regla recursivamente. Si esa representación no está implementada, la combinación debe quedar rechazada o marcada como limitación; no se declara segura por usar `const`.
- El código Vega que no utiliza FFI no debe pagar costes añadidos por el soporte C, Rust o C++. En llamadas FFI se prefieren llamadas directas o puentes generados mínimos, préstamos sin copia y conversiones solo cuando sean necesarias. No se eliminan comprobaciones ni destructores por rendimiento; los costes deben medirse.
- Callbacks, async/futures, reentrada y concurrencia requieren contratos explícitos de vida útil, cancelación, hilo, sincronización, errores y destrucción. Sin ellos se rechazan.
- Todo cambio de layout/prototipo/ownership debe versionar el ABI o invalidar el manifiesto de compatibilidad del toolchain y probar una integración real con el backend correspondiente.

- Rust nativo (extern "Rust") no ofrece garantías de estabilidad entre versiones de rustc; su integración debe fijar e identificar el toolchain, target, perfil, estrategia de panic y dependencias. No confundirlo con Rust exportando extern "C".
- C++ no tiene una única ABI binaria universal. Cada importación debe identificar plataforma, familia ABI (por ejemplo Itanium o MSVC), compilador, biblioteca estándar, opciones relevantes y runtime.


**Manifiesto de compatibilidad C:** el esquema JSON v1 y su fingerprint SHA-256 están implementados en `src/ffi_manifest.rs`. `--seal-ffi-manifest borrador.json programa.lang` deriva la interfaz del AST y sella los datos del compilador detectado; `--check-ffi-manifest manifiesto.json programa.lang` vuelve a derivar la interfaz y compara el toolchain real resuelto por `CC`/`--cc`. Solo GCC y Clang están habilitados. El ABI C v2 y el esquema del manifiesto son versiones independientes. CI comprueba aceptación y rechazo ante una firma distinta. Aún no se verifica el hash del binario nativo ni se autentica al proveedor; las funciones externas genéricas tampoco se derivan automáticamente hasta enumerar las especializaciones concretas. Rust y C++ quedan para el futuro y no se implementan en esta etapa.

**Estado implementado y límite pendiente del backend C:** `read String` externo ya usa `lg_str_view`, sin campo `heap`, y la llamada solo proyecta `ptr` + `len` desde un descriptor local. La vista sigue siendo un préstamo y el adaptador C debe respetar su duración: el lenguaje no puede impedir que un binario C hostil retenga un puntero. Los préstamos `read`/`mut` de registros con recursos embebidos, contenedores propietarios y `mut String` se rechazan en codegen hasta diseñar e implementar vistas ABI recursivas o un protocolo de mutación propietario seguro. Véase [REGLAS_FFI_C.md](REGLAS_FFI_C.md), [FFI_ABI.md](FFI_ABI.md) y [FFI_C_ABI.md](FFI_C_ABI.md).

## 5. Compartición y concurrencia

- Shared[T] representa propiedad compartida con conteo de referencias e inmutabilidad por defecto.
- Para mutación compartida se usa una primitiva de sincronización, por ejemplo Shared[Mutex[T]].
- Weak[T] permite referencias débiles y ayuda a evitar ciclos.
- Un hilo solo puede recibir valores transferidos como own que sean Send, o valores compartidos cuya API garantice acceso seguro.
- No se pueden enviar préstamos locales ni vistas a otros hilos.
- No declarar Vega seguro frente a data races hasta tener APIs de concurrencia Vega, reglas verificadas por el compilador y pruebas de extremo a extremo con herramientas adecuadas (incluido ThreadSanitizer cuando sea compatible).

## 6. Colecciones, iteradores y vistas

- for x in lista presta la colección durante la iteración y evita modificaciones incompatibles.
- for x in mut lista permite mutar elementos conforme a las reglas de préstamo mutable.
- Las cadenas perezosas iter().filter(...).map(...) se consumen en la misma expresión y no se guardan en variables o structs en el diseño inicial.
- Para conservar resultados se usa collect() o índices/colecciones propietarias.
- El runtime debe comprobar límites y errores de acceso; el codegen nunca debe convertir un acceso inválido en comportamiento indefinido.

## 7. Mutabilidad local: regla y pendiente sintáctica

La decisión es inmutabilidad por defecto. Una variable no debe poder modificarse libremente después de inicializarse; la mutación requiere declaración/marcador explícito y comprobación del compilador.

La EBNF inicial incluida abajo no expresa inequívocamente cómo declarar una variable local mutable: su producción de asignación no incluye un marcador de declaración. Por tanto:
- No inferir que todas las variables son mutables por defecto.
- No inventar sintaxis en parser o ejemplos sin actualizar esta especificación.
- Resolver y documentar la forma sintáctica de declarar/reinicializar variables mutables antes de implementar esa parte.
- Distinguir mutabilidad del binding de un préstamo mutable de argumento.

## 8. Gramática inicial (EBNF)

NEWLINE, INDENT y DEDENT los genera el lexer.

    programa   = { item } ;
    item       = import | extern | fn | struct | enum | trait | impl ;

    import     = "import" ruta NEWLINE ;
    ruta       = IDENT { "." IDENT } ;

    fn         = { attr } [ "async" ] "fn" IDENT [ generics ]
                 "(" [ params ] ")" [ "->" tipo [ "from" IDENT ] ]
                 ":" bloque ;
    params     = param { "," param } ;
    param      = ( [ "mut" | "own" ] "self" )
               | ( IDENT ":" [ "mut" | "own" ] tipo ) ;

    struct     = { attr } "struct" IDENT [ generics ] ":"
                 NEWLINE INDENT { campo } DEDENT ;
    campo      = IDENT ":" tipo NEWLINE ;

    enum       = { attr } "enum" IDENT [ generics ] ":"
                 NEWLINE INDENT { variante } DEDENT ;
    variante   = { attr } IDENT [ "(" vcampo { "," vcampo } ")" ] NEWLINE ;
    vcampo     = [ IDENT ":" ] tipo ;

    trait      = "trait" IDENT [ generics ] ":"
                 NEWLINE INDENT { fn | firma } DEDENT ;
    firma      = "fn" IDENT "(" [ params ] ")" [ "->" tipo ] NEWLINE ;

    impl       = "impl" tipo [ "for" tipo ] ":"
                 NEWLINE INDENT { fn } DEDENT ;

    extern     = "extern" ruta ":" NEWLINE INDENT { extern_item } DEDENT ;
    extern_item= extern_type | extern_fn ;
    extern_type= "type" IDENT [ ":" NEWLINE INDENT { campo } DEDENT ] NEWLINE ;
    extern_fn  = [ "async" ] "fn" IDENT [ generics ]
                 "(" [ extern_params ] ")" "->" tipo NEWLINE ;
    extern_params = extern_param { "," extern_param } ;
    extern_param  = "self" ":" [ "mut" | "own" ] tipo
                  | IDENT ":" [ "mut" | "own" ] tipo ;

    attr       = "@" IDENT [ "(" IDENT { "," IDENT } ")" ] NEWLINE ;
    generics   = "[" gparam { "," gparam } "]" ;
    gparam     = IDENT [ ":" tipo { "+" tipo } ] ;

    tipo       = IDENT [ "[" tipo { "," tipo } "]" ] ;

    bloque     = NEWLINE INDENT { sentencia } DEDENT ;
    sentencia  = asignacion | retorno | si | mientras | para
               | match | "break" NEWLINE | "continue" NEWLINE
               | expr NEWLINE ;

    asignacion = lugar [ ":" tipo ] "=" expr NEWLINE ;
    lugar      = IDENT { "." IDENT | "[" expr "]" } ;
    retorno    = "return" [ expr ] NEWLINE ;

    si         = "if" expr ":" bloque
                 { "elif" expr ":" bloque }
                 [ "else" ":" bloque ] ;
    mientras   = "while" expr ":" bloque ;
    para       = "for" patron "in" [ "mut" ] expr ":" bloque ;

    match      = "match" expr ":" NEWLINE INDENT { brazo } DEDENT ;
    brazo      = patron "->" ( expr NEWLINE | bloque ) ;

    patron     = "_" | LITERAL | IDENT
               | IDENT "(" patron { "," patron } ")" ;

    expr       = lambda | or ;
    lambda     = "|" [ IDENT { "," IDENT } ] "|" expr ;
    or         = and { "or" and } ;
    and        = no { "and" no } ;
    no         = [ "not" ] comparacion ;
    comparacion= suma [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) suma ] ;
    suma       = mult { ( "+" | "-" ) mult } ;
    mult       = unario { ( "*" | "/" | "%" ) unario } ;
    unario     = [ "-" ] postfijo ;
    postfijo   = primario { "." IDENT | "[" expr "]"
                          | "(" [ args ] ")" | "?" } ;
    args       = arg { "," arg } ;
    arg        = [ "mut" ] expr ;
    primario   = LITERAL | IDENT | "(" expr ")"
               | "await" postfijo
               | "[" [ expr { "," expr } ] "]"
               | "{" [ expr ":" expr { "," expr ":" expr } ] "}" ;

### Reglas del lexer

- INDENT y DEDENT se generan con una pila de niveles.
- Cuatro espacios por nivel; rechazar tabs y mezclas ambiguas.
- Dentro de (), [] y {}, los saltos de línea se ignoran para la estructura sintáctica.
- Los comentarios comienzan con #.
- Literales: enteros (incluido 1_000), flotantes, strings con comillas dobles y true/false.
- Reservadas: fn struct enum trait impl import if elif else while for in match return break continue async await mut own self from and or not true false.

## Política de operaciones inseguras y frontera FFI en v0

- Vega v0 no incluye bloques ni expresiones `unsafe`. El compilador no ofrece una vía para omitir el análisis de tipos, propiedad, préstamos, vidas útiles, aliasing, layout o destrucción.
- Una declaración `extern`, un manifiesto o un contrato FFI describe la frontera y las obligaciones esperadas; no demuestra por sí mismo que la biblioteca binaria las cumpla ni convierte automáticamente la llamada en segura.
- No se admiten marcadores `trusted` o `extern_verified` como sustitutos de auditoría, pruebas de conformidad o verificación del contrato real. Ninguna anotación puede elevar por sí sola una implementación externa a código verificado.
- Un posible diseño futuro de `unsafe` deberá ser explícito y acotado: solo podrá autorizar operaciones inseguras enumeradas, manteniendo activos el chequeo de tipos y las reglas de propiedad donde sean aplicables. Deberá definir obligaciones verificables para punteros, validez, alineamiento, aliasing, duración, inicialización, allocator/deallocator, concurrencia y destrucción.
- Las abstracciones seguras deberán encapsular esas operaciones y demostrar sus invariantes mediante contratos, pruebas positivas y negativas y revisión del adaptador. La presencia futura de `unsafe` no eliminará la frontera de confianza FFI ni permitirá asumir que una biblioteca externa cumple su contrato.
- Este diseño futuro no habilita sintaxis ni capacidades en v0. Cualquier incorporación requiere una decisión de diseño y una fase de implementación/certificación aprobadas por separado.

## 9. Fuera de alcance de v0

Se dejan fuera deliberadamente: closures con bloques, bloques/expresiones `unsafe`, ABI FFI asíncrono/futures, métodos externos genéricos, callbacks C con valores función, módulos anidados y visibilidad pub. El ABI C v2 síncrono para funciones y métodos externos declarados, tipos opacos, registros externos, transferencia `own` y destructores está implementado y se especifica en [FFI_C_ABI.md](FFI_C_ABI.md).

## 10. Obligaciones del compilador y runtime

La especificación se aplica a todas las capas, no solo al frontend Rust:

1. Lexer/parser: reconocer la gramática y producir diagnósticos precisos.
2. Type checker: comprobar tipos, genéricos, traits, constructores y exhaustividad.
3. Ownership checker: aplicar movimientos, préstamos, mutabilidad, aliasing y flujo de control.
4. Codegen C: preservar la semántica validada; nunca emitir C que use memoria liberada, salte límites o invalide exclusividad.
5. Runtime: definir operaciones seguras para colecciones, strings, Option/Result, memoria y errores.
6. Pruebas: positivos y negativos, ejecución del C generado, límites, liberación y estrés. Validar comportamiento observable, no solo aceptación del parser.
7. CI: cualquier fallo de formato, compilación, lint, pruebas del compilador o suite de seguridad debe bloquear la validación.

ASan/UBSan solo detectan problemas en caminos ejecutados; no son prueba formal. Un harness C con ThreadSanitizer valida el detector/toolchain, pero no demuestra por sí mismo que Vega sea seguro en concurrencia.

## 11. Protocolo obligatorio para agentes

Antes de cambiar el lenguaje:
1. Leer este documento y AGENTS.md.
2. Identificar qué reglas de diseño afecta el cambio.
3. Revisar la implementación y las pruebas reales; no asumir que una función está completa por estar especificada aquí.
4. Si código y diseño discrepan, informar la discrepancia y corregir coherentemente todas las capas necesarias.
5. Añadir pruebas positivas y negativas para cada cambio semántico.
6. Si se modifica codegen/runtime, probar también el C generado y los caminos de error relevantes.
7. Actualizar esta especificación cuando se apruebe un cambio de diseño.
8. No afirmar que una garantía existe hasta que esté implementada y probada.

Nunca cambiar silenciosamente la sintaxis, debilitar ownership, aceptar errores de tipos, omitir pruebas, confundir pruebas C con garantías de Vega ni declarar CI exitoso sin evidencia.


## 3.2 Catálogo ampliado y estructuras de datos planificadas

El catálogo ampliado de tipos numéricos, precisión arbitraria, decimales, racionales, complejos, bits y autodiferenciación se mantiene en [tipos.md](tipos.md). El catálogo de colecciones, contenedores, árboles, grafos, tensores, estructuras sparse, texto Unicode avanzado, literales y backpropagation se mantiene en [coleciones_estructuras.md](coleciones_estructuras.md).

Estos catálogos son roadmap de diseño, no habilitación automática de sintaxis ni afirmación de soporte en v0. Se mantienen los nombres ya aprobados (`List`, `Map`, `Set`, `SortedMap`, `SortedSet`, `Deque`), el modelo de propiedad/IR/Drop vigente y la regla de rechazo conservador. Cualquier cambio que convierta una entrada planificada en parte normativa de v0 requiere especificación de semántica, implementación y certificación de extremo a extremo.


## Subsistema planificado de fórmulas nativas y unidades

La arquitectura normativa de diseño, sus etapas y sus criterios de aceptación se describen en [formulas_nativas.md](formulas_nativas.md). Este subsistema no forma parte del soporte implementado de v0 por el hecho de documentarse.

Las fórmulas científicas, geométricas y estadísticas se definirán como código Vega en un catálogo embebido. Durante la etapa actual, el compilador escrito en Rust aporta la infraestructura de análisis dimensional, unidades, validación del catálogo y lowering; no contiene una implementación Rust individual de cada fórmula. En la futura etapa de self-hosting, esa infraestructura podrá migrarse a Vega cuando el compilador pueda compilarse a sí mismo. Las fórmulas del catálogo no cambian de lenguaje entre etapas.

Las definiciones y llamadas deberán pasar por el frontend y convertirse a la Verified IR/Resource SSA común antes de llegar a C o ASM. No se permite una semántica matemática o backend paralelo. La documentación fija un diseño y un orden futuro; no habilita sintaxis, tipos ni capacidades de v0 ni altera las fases activas de PR #10.

---

## Referencia normativa del catálogo y contratos de tipos

La especificación v0 establece los principios generales y el alcance del lenguaje. Las fichas operativas por familia, sus invariantes, operaciones, ownership, préstamos, layout, errores, composición y criterios de conformidad se centralizan en [contratos_tipos.md](contratos_tipos.md), secciones 1–13. El catálogo y el estado observado se mantienen en [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md); la explicación y roadmap en [tipos.md](tipos.md); las colecciones y estructuras en [coleciones_estructuras.md](coleciones_estructuras.md).

En caso de diferencia, la regla normativa específica de contratos_tipos.md gobierna el contrato del tipo; esta especificación gobierna los principios y límites generales de v0. Ningún documento de catálogo o roadmap habilita por sí solo una característica. El soporte se declara por separado para frontend, IR verificada, runtime/backend y certificación, con target y especialización identificados. Las familias futuras permanecen planificadas hasta que el pipeline completo y sus pruebas lo demuestren. Esta actualización es documental y no cambia sintaxis, fases, implementación ni criterios técnicos del PR.
