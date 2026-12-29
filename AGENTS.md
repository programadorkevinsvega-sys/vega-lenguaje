# Instrucciones para agentes de código

## Fuentes normativas y arquitectura aprobada

La refactorización arquitectónica en curso se registra en
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) y
[docs/REFACTORING_ARCHITECTURE_PROGRESS.md](docs/REFACTORING_ARCHITECTURE_PROGRESS.md).
Trata esos documentos como mapa de estructura observada y estado de trabajo,
no como afirmación de que la arquitectura objetivo esté completa. Las
refactorizaciones deben priorizar movimientos y extracciones exactos, con
commits pequeños; informa por separado cualquier línea reescrita y justifica
por qué era imprescindible. No elimines ni debilites pruebas para facilitar
una separación.

Antes de implementar cambios, consulta la fuente canónica pertinente:

- [Especificación normativa v0](docs/ESPECIFICACION_V0.md).
- [Arquitectura del compilador](docs/ARQUITECTURA_COMPILADOR.md), [IR](docs/IR_VEGA_V0.md), [modelo de ownership](docs/RESOURCE_SSA_OWNER_MODEL.md) y [backends](docs/BACKENDS_C_ASM.md).
- [Vega Formal Verification](docs/VERIFICACION_FORMAL.md), [semántica formal](docs/SEMANTICA_FORMAL_VEGA.md) y [roadmap VFV](docs/ROADMAP_VERIFICACION_FORMAL.md).
- [Vega DX/AX](docs/EXPERIENCIA_DESARROLLADOR_AGENTES.md), [diagnósticos](docs/DIAGNOSTICOS_Y_EXPLICACIONES.md), [interfaz de agentes](docs/INTERFAZ_AGENTES_IA.md) y [roadmap DX/AX](docs/ROADMAP_DX_AX.md).
- [Integración LSP/MCP](docs/VEGA_AI_INTEGRATION.md), [computación paralela](docs/COMPUTACION_PARALELA_VEGA.md), [aceleración por hardware](docs/ACELERACION_HARDWARE_VEGA.md) y [roadmap AI/Parallel/Bootstrap](docs/ROADMAP_AI_PARALLEL_BOOTSTRAP.md).
- [Verified Bootstrap](docs/VEGA_VERIFIED_BOOTSTRAP.md), [registro de confianza](docs/VEGA_TRUST_CHAIN.md) y [política Rust → Vega](docs/IMPLEMENTATION_LANGUAGE_POLICY.md).
- Propuesta futura de OOP opcional: [semántica](docs/OOP_VEGA.md), [arquitectura](docs/OOP_ARCHITECTURE.md) y [roadmap](docs/ROADMAP_OOP.md); sus obligaciones formales constan en [ROADMAP_VERIFICACION_FORMAL.md](docs/ROADMAP_VERIFICACION_FORMAL.md).
- Diseño futuro del [Vega Automatic Testing Engine](docs/AUTOMATIC_TESTING_VEGA.md), [arquitectura](docs/TEST_GENERATION_ARCHITECTURE.md) y [roadmap](docs/ROADMAP_AUTOMATIC_TESTING.md).

Los documentos `MISION_*_COMPLETA.md` conservan las solicitudes originales; no sustituyen las especificaciones canónicas ni sus roadmaps. Ante una diferencia, prevalecen la especificación normativa del lenguaje y los documentos canónicos enlazados arriba. Comprueba el estado real del código y del CI del commit antes de afirmar que una capacidad está implementada o certificada.


## Calidad obligatoria para cambios Rust

Antes de considerar terminado cualquier cambio en Rust:

1. Ejecuta `cargo fmt --all` para aplicar el formato.
2. Ejecuta `cargo fmt --all -- --check` para verificarlo.
3. Ejecuta `cargo check --all-targets`.
4. Ejecuta `cargo clippy --all-targets --all-features -- -D warnings`.
5. Ejecuta `cargo build --verbose`.

Todos los comandos deben terminar correctamente. No afirmes que una comprobación pasó si no se ejecutó y no se observó su resultado.

## Cómo resolver avisos de Clippy

- Corrige la causa del aviso, no lo ocultes.
- No agregues `#[allow(...)]`, no reduzcas el nivel de lint y no elimines `-D warnings` para hacer pasar CI.
- Conserva la semántica y el comportamiento del programa; evita refactorizaciones ajenas al aviso.
- Usa las sugerencias de Clippy solo cuando sean equivalentes en comportamiento y compatibles con la versión de Rust del proyecto.
- Si una sugerencia puede cambiar el comportamiento, explica el riesgo y no la apliques sin verificarla.
- Después de corregir avisos, vuelve a ejecutar toda la secuencia de calidad, no solo Clippy.

## Backends de salida C y ensamblador

- Vega ofrece backends de generación independientes seleccionados con `--backend=c` o `--backend=asm`. C sigue siendo el predeterminado; `--emit-c` y `--emit-asm` solo imprimen sus respectivos fuentes.
- El frontend común debe ejecutar lexer, parser, type checker, contratos y ownership antes de cualquier backend. Ningún backend puede saltarse o debilitar esos análisis.
- ASM no puede convertirse en una traducción C ni usar el C generado como paso oculto. Si una construcción no tiene lowering ASM verificado, debe producir un error y nunca hacer fallback automático a C.
- Lee y respeta [docs/BACKENDS_C_ASM.md](docs/BACKENDS_C_ASM.md). La plataforma ASM actualmente declarada es x86-64 Linux/System V/GNU AT&T. Su soporte no es solo escalar: existe un subconjunto de instrucciones, valores, terminadores y tipos Resource clasificado por el inventario de `src/asm_string_codegen.rs`; cada tipo/operación debe consultarse contra el lowering real y los fixtures ejecutados. No declarar paridad general con C ni soporte por el mero hecho de que una variante aparezca en el clasificador.
- `ir_lowering::lower` traduce el frontend a Resource SSA autocontenida y su low-level verificado antes de cruzar la frontera de backend. `ResourceSsaModule` y `ResourceLowLevelModule` no conservan un snapshot `FrontendModule`; `resource_ir::verify` valida metadata, funciones, OwnerModel, operaciones y layouts desde sus propios datos. `VerifiedBackendModule::lower_and_verify` valida el bundle ya enlazado y deriva planes Drop desde Resource SSA/metadata, sin volver a bajar ni consultar el frontend. El wrapper de backend guarda el módulo con `frontend=None`; hay pruebas de verificación/emisión tras quitar el frontend. La preservación formal frontend→IR continúa pendiente. ASM tiene rutas scalar y Resource con límites distintos; consulta el dispatcher y el inventario `tests/seguridad/asm-supported-execution-v1.json`: cada variante Supported debe enlazar un fixture que el lowering observa y la auditoría ejecuta en ambos backends. C y ASM no deben describirse como si compartieran actualmente un único lowering low-level completo.
- La CLI DX/AX tiene productores JSON reales para `--format=json` (check exitoso), `--capabilities --format=json` y `--agent-context --format=json <programa.lang>`. `tests/seguridad/validate_dxax_schemas.py` valida todos los documentos JSON Schema y contrasta esos tres productores con schemas activos, además de probar rechazos de mutaciones inválidas. Los schemas de build, test, símbolo, MCP y proof siguen sin productores reales/compatibilidad integral; no presentar el gate DX/AX completo como cerrado por esta cobertura parcial.
- La IR no puede perder efectos semánticos de ownership, préstamos, movimiento, destrucción, límites o contratos. No extrapoles soporte a todo el backend: habilita únicamente las construcciones cuyo lowering, layout y Drop estén implementados y probados para el backend/target exactos.
- Lee [docs/IR_VEGA_V0.md](docs/IR_VEGA_V0.md) antes de cambiar o consumir la IR. `src/verified_ir.rs` contiene el modelo v0 y su verificador independiente; sus invariantes y límites son explícitos.
- La compilación normal debe ejecutar `ir_lowering::lower` y `verified_ir::verify` después de typeck/ownership y antes de cualquier generador. No añadas una ruta de codegen que omita este gate.
- `TypeFacts` y `OwnershipFacts` son las fuentes de tipos y accesos comprobados del lowering. No deduzcas modos por nombres de funciones, no asumas `read` para contratos desconocidos y no conviertas `Unknown/dyn` a un tipo concreto salvo el `AnyRead` explícito de parámetros polimórficos read.
- Las claves por identidad de Expr en los hechos del frontend son efímeras y solo válidas mientras se utiliza el mismo AST inmutable en esa compilación. No serializarlas ni almacenarlas fuera de ese ámbito.
- El frontend genera `FrontendFunction.ownership_cfg` en `src/ownership_cfg.rs`: CFG real para ramas, bucles, match, break/continue y return; una única secuencia ordenada de `OwnershipInstruction::Event` y `OwnershipInstruction::Operation`; eventos Init/Read/Move/BorrowShared/BorrowMut/EndBorrow/Drop; préstamos con LoanId, origen, titular y IDs alias al unir ramas compatibles; proyecciones Field/VariantField y análisis de caminos a punto fijo. El verificador reconstruye el CFG esperado y valida el orden y el contenido. Este CFG sigue siendo parte de `Module.frontend`, no la IR low-level SSA consumida por los backends.
- `FrontendModule.layouts` y `src/drop_glue.rs` participan actualmente en la creación/verificación de layouts y planes recursivos Drop del bundle de backend. Algunos structs, enums y recursos sí tienen lowering y ejecución en subconjuntos C/ASM; no los rechaces globalmente por instrucciones antiguas, pero tampoco generalices su soporte. Habilita únicamente las combinaciones probadas de tipo, operación, layout, Drop, backend y target. `Future[T]` conserva el límite `DeferredAsyncFuture` hasta implementar y probar su state machine.
- Cada expresión propietaria que no sea un lugar obtiene un slot temporal oculto `ValueId -> LocalId`. El CFG registra su inicialización, el movimiento hacia el binding/retorno o el `Drop` al finalizar la expresión/ámbito. Las expresiones `?` sobre `Option`/`Result` generan bloques `Try(success,error)` y una salida `Propagate` en la rama de error, con préstamos temporales finalizados y limpieza explícita antes de salir.
- La nueva verificación complementa, no sustituye, al checker de ownership AST. Mantén las dos barreras hasta que la IR low-level y ambos backends consuman el mismo contrato probado.
- La ruta de producción C utiliza `VerifiedBackendModule` y emite desde Resource SSA/Resource low-level más metadata y planes Drop; la construcción del bundle aún parte de hechos frontend y no está completamente desacoplada. ASM dispone de rutas escalar y Resource con subsets distintos. La ruta Rust continúa siendo Cargo/rustc y separada. No afirmes que los tres backends consumen exactamente la misma IR low-level ni que la cadena frontend→ejecutable esté formalmente demostrada.
- No ampliar el lowering para campos, movimientos parciales, vistas retornadas, genéricos o recursos complejos sin extender antes la IR, su verificador y las pruebas positivas/negativas correspondientes.
- No representar tipos Vega desconocidos, referencias ni recursos mediante enteros o punteros genéricos para evitar un rechazo. No omitir destructores ni comprobaciones.
- Añadir fixtures diferenciales que compilen y ejecuten el mismo subconjunto en C y ASM y comparen salida/código de salida. Añadir negativos por cada tipo/operación que el ASM no implemente.
- La integración Rust nativa continúa como ruta Cargo/rustc independiente. Sin selección explícita C/ASM, `extern "Rust"` mantiene su ruta actual. No crear programas mixtos C/Rust ni wrappers C para invocar Rust.
- C++ sigue sujeto a su roadmap FFI y no debe implementarse sin completar sus contratos y gates. Self-hosting es una meta arquitectónica aprobada: no se inicia durante P0; se aborda después mediante [ROADMAP_VERIFICACION_FORMAL.md](docs/ROADMAP_VERIFICACION_FORMAL.md), [VEGA_VERIFIED_BOOTSTRAP.md](docs/VEGA_VERIFIED_BOOTSTRAP.md) y [IMPLEMENTATION_LANGUAGE_POLICY.md](docs/IMPLEMENTATION_LANGUAGE_POLICY.md). No requiere migrar todo LSP/MCP/Lean/tooling a Vega.

## Interoperabilidad nativa multi-ABI: reglas no negociables

Antes de crear o modificar interoperabilidad con C, Rust o C++, leer obligatoriamente:
- [docs/REGLAS_FFI_C.md](docs/REGLAS_FFI_C.md), reglas normativas comunes de seguridad y rendimiento para todos los ABI.
- [docs/FFI_ABI.md](docs/FFI_ABI.md), arquitectura común y especificación normativa de C, Rust y C++.
- [docs/FFI_C_ABI.md](docs/FFI_C_ABI.md), representación y límites que están realmente implementados para C.
- La sección 4.6 y siguientes de [docs/ESPECIFICACION_V0.md](docs/ESPECIFICACION_V0.md).

Obligaciones para todo cambio FFI:
- C, Rust y C++ son fronteras de confianza; una declaración `extern` no demuestra por sí sola que la biblioteca, runtime o puente cumpla el contrato.
- Los tres backends deben compartir el mismo contrato intermedio y las mismas reglas de tipos, ownership, préstamos, exclusividad, movimientos y destrucción. No crear verificadores semánticos divergentes.
- Nunca debilitar las garantías de Vega para hacer compatible una biblioteca externa. Rechazar en compilación las capacidades o combinaciones sin contrato o representación segura.
- El ABI debe seleccionarse y verificarse explícitamente. No asumir que `extern "Rust"` es estable entre versiones de `rustc`; no asumir que C++ tiene un ABI universal. Comprobar toolchain, target, runtime y perfil ABI.
- Los puentes Rust/C++ que sean necesarios deben ser generados y administrados por Vega y compilados con el toolchain correspondiente; no exigir una fachada C manual ni inferir nombres/layouts binarios.
- No pasar recursos propietarios como si fueran vistas `read`. En C, `const` no demuestra que un puntero no escape y `read String` requiere una vista ABI sin metadatos de propiedad (`lg_str_view`). Si una representación segura aún no existe, rechazarla.
- Todo `mut` debe mantener exclusividad e invariantes; todo `own` debe transferir un único dueño y destructor compatible en todos los caminos.
- No exponer layouts privados del runtime. Versionar el ABI C y registrar fingerprints verificables para toolchains/perfiles Rust y C++.
- El manifiesto Rust debe incluir tipos genéricos recursivos y `from`, hashes de Cargo config/flags relevantes y el fingerprint de todo crate local `path` en el grafo; `Cargo.lock` no fija el contenido de esas dependencias.
- La etapa activa del manifiesto es solo C v2. `--seal-ffi-manifest borrador.json programa.lang` y `--check-ffi-manifest manifiesto.json programa.lang` deben obtener firmas y ownership directamente del AST Vega y resolver GCC/Clang reales mediante `CC`/`--cc`. Nunca aceptar un target o versión escritos manualmente como prueba del entorno.
- El backend `extern "Rust"` debe generar llamadas Rust nativas compiladas por Cargo; no crear thunks `extern "C"` para invocar APIs Rust. `--build` usa `cargo metadata --locked` y `cargo build --locked`, exige `Cargo.lock` y genera un manifiesto Rust separado del esquema C. En el subconjunto implementado, `read`/`mut`/`own` se traducen a `&T`/`&mut T`/move y los handles opacos conservan su tipo Rust real para que `Drop` ejecute en Rust.
- Para FFI Rust, `String` es propietario; `read String` se invoca como `&str`, `mut String` como `&mut String` y `own String` mueve el valor. `str` solo puede cruzar como `read`; un retorno `str` exige `from <param>`/`from self`, y el checker debe conservar el préstamo hasta el último uso. Nunca copiar ni reconstruir manualmente referencias Rust mediante punteros.
- `Result[T, E]` debe preservar recursivamente sus tipos en el manifiesto y la generación Rust. `?` solo se habilita con un retorno Rust `Result` compatible; conversiones entre errores Rust opacos se dejan a `rustc` y Cargo, nunca se presumen desde los nombres. No permitir vistas anidadas en contenedores propietarios.
- La ABI `extern "Rust"` no es estable entre versiones de `rustc`: siempre compilar caller y dependencias con el mismo toolchain/Cargo, fijar el target host, respetar `Cargo.lock` y registrar toolchain, config Cargo y flags que afecten al build. No enlazar artefactos Rust precompilados suponiendo compatibilidad binaria entre toolchains.
- El backend Rust inicial solo cubre el subconjunto documentado en `docs/FFI_ABI.md`; ampliar tipos, lifetimes, panic, perfil, target o builds mixtos requiere tests reales con Cargo y no debe relajarse el checker común.
- En esta etapa, rechazar siempre funciones/métodos Rust genéricos y async, programas que mezclen declaraciones extern C y extern Rust, y cualquier solicitud de conversión automática de panic a errores Vega. Mantener pruebas negativas de ambos backends y una prueba de ejecución que demuestre que los panics siguen siendo nativos.
- Rust ABI ya tiene un backend nativo inicial en `src/rust_codegen.rs`, manifiesto Cargo en `src/rust_manifest.rs` y pruebas de integración con una biblioteca real bajo `tests/fixtures/rust-native`. El compilador genera un binario Rust dentro del paquete Cargo; las llamadas a funciones/métodos Rust son rutas Rust normales verificadas por `rustc`, nunca ABI C. La cobertura es limitada y debe describirse exactamente; no declarar soporte para signatures, tipos o profiles no probados. C++ sigue siendo arquitectura futura y no debe implementarse hasta una tarea explícita.
- Toda modificación del manifiesto debe añadir pruebas positivas/negativas y fixtures Vega que cubran derivación AST y firma incompatible; probar `--seal-ffi-manifest` y `--check-ffi-manifest` en CI. No mantener un JSON paralelo para las firmas esperadas.
- `src/ffi_toolchain.rs` es la única fuente del contexto C en tiempo de ejecución; el AST es la única fuente de firmas. No crear una segunda tabla o JSON para esas dos fuentes.
- El código Vega que no usa FFI no debe pagar costes de FFI. Evitar copias, asignaciones, boxing o despacho innecesarios sin quitar comprobaciones de seguridad.
- Los cambios de rendimiento deben aportar medidas reproducibles; los cambios semánticos/ABI deben incluir pruebas negativas e integración real con el toolchain de cada backend modificado.
- No afirmar que sanitizadores o tests prueban que una biblioteca C, Rust o C++ arbitraria sea segura.
- Si una biblioteca no confiable necesita aislamiento, usar una frontera de proceso; no presentar FFI in-process como sandbox.
- Marcar como pendiente cualquier regla que todavía no esté implementada. No documentar una capacidad futura como existente.

## Política de implementación Rust → Vega

Rust es la implementación inicial del compilador y del tooling host según [docs/IMPLEMENTATION_LANGUAGE_POLICY.md](docs/IMPLEMENTATION_LANGUAGE_POLICY.md). LSP y MCP pueden permanecer en Rust después del self-hosting. Lean 4 es el kernel inicial seleccionado para VFV; no se sustituye sin una ruta independiente de confianza. No iniciar migraciones durante P0 ni imponer que todas las herramientas se escriban en Vega.

## Estado y orden de trabajo

P0 continúa siendo el gate prioritario. Las nuevas fases VFV, DX/AX, LSP/MCP, Parallel/Hardware y Verified Bootstrap están aprobadas como arquitectura, pero no se implementan antes de cumplir sus dependencias. La propuesta OOP es futura y no normativa: no implementar sintaxis ni semántica OOP antes del gate de entrada completo de [ROADMAP_OOP.md](docs/ROADMAP_OOP.md), incluida la finalización de la modularización PR #13, el límite de 300 líneas sin excesos, la preservación de pruebas, P0/CI y la aprobación explícita de contratos. El Vega Automatic Testing Engine también permanece en documentación/diseño: no implementar la fase TEST antes de cerrar la refactorización arquitectónica y P0 según [ROADMAP_AUTOMATIC_TESTING.md](docs/ROADMAP_AUTOMATIC_TESTING.md), ni sustituir o debilitar la suite manual/de seguridad existente; tests y fuzzing no son pruebas formales. El estado se determina con el commit, la auditoría, la instrumentación y CI actuales; nunca se copia un estado histórico como si fuera actual.

## Entrega

Resume los archivos modificados, los comandos ejecutados y sus resultados. Si no puedes ejecutar una comprobación, indícalo expresamente y no declares CI exitoso.

## Certificación integral de seguridad

Antes de modificar ownership, typeck, codegen, runtime, APIs externas, fuzzing o concurrencia, leer también [docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md](docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md). Sus siete frentes y la pasada única de CI son criterios obligatorios de aceptación; no se debe marcar un frente como completado solo por documentarlo o probarlo de forma aislada.

Los contratos externos se declaran en `contracts/externals.vgc`. Antes de añadir o cambiar llamadas externas, revisar ese manifiesto y `src/contracts.rs`; no introducir whitelists por nombre ni asumir modos. Todo contrato debe declarar firma tipada completa, modos de parámetros y receptor, y `from` cuando retorne una vista.

## Especificación del lenguaje Vega

Antes de modificar el lenguaje, lee obligatoriamente [docs/ESPECIFICACION_V0.md](docs/ESPECIFICACION_V0.md). Es la referencia normativa de las decisiones de diseño de Vega v0: sintaxis, tipos, ownership, préstamos, mutabilidad, errores, traits, genéricos, concurrencia, codegen y runtime.

- No cambies decisiones de diseño de forma implícita ni adaptes la especificación a una limitación accidental del código.
- Distingue siempre entre funcionalidad especificada y funcionalidad realmente implementada.
- Si código, pruebas y especificación discrepan, identifica la discrepancia y resuélvela en todas las capas afectadas; no debilites las garantías para hacer pasar CI.
- Añade pruebas positivas y negativas para cambios semánticos, incluyendo ejecución del C generado cuando corresponda.
- Si se aprueba un cambio de diseño, actualiza la especificación en el mismo conjunto de cambios.

- Describe con precisión la relación con Rust: Vega adopta como fundamento los principios de propiedad única, movimientos, préstamos compartidos/mutables, vidas útiles y destrucción determinista del modelo de Rust. No presentes esos fundamentos como una invención exclusiva de Vega ni afirmes que son el único modelo posible de seguridad de memoria.
- Distingue los fundamentos adoptados de la especificación de Vega: sintaxis, reglas de tipos/conversiones, contratos, inferencia, análisis de flujo, IR, Drop y límites de backend son decisiones normativas de Vega. No afirmes equivalencia completa con el compilador de Rust ni que Vega reproduce toda su sintaxis o mecanismos.
- Los literales de texto (`"Hola"`) son la forma directa de escribir texto; al materializarse como `String` tienen buffer propietario. `String("Hola")` no es un constructor especial ni una conversión implícita aprobada. No documentes `String::from`/`String::new` como API Vega hasta que sus firmas estén definidas e implementadas.
- Vega v0 no tiene `unsafe` en código fuente. `extern`, manifiestos y contratos FFI no prueban el comportamiento de la biblioteca externa. No introducir `trusted`/`extern_verified` como atajos de confianza. Un posible `unsafe` futuro requiere decisión de diseño, alcance acotado, operaciones enumeradas, obligaciones explícitas y wrappers seguros probados; no habilitarlo por documentación.
- Vega distingue tipos habituales y tipos explícitos según `docs/ESPECIFICACION_V0.md` y `docs/tipos.md`; esta clasificación describe la experiencia de uso, no porcentajes de código ni soporte ya certificado.
- Los tipos habituales incluyen `Int`, `UInt`, `Float`, `Bool`, `Char`, `String`, `str`, `List`, `Map`, `Set`, `Option` y `Result`; los tipos explícitos incluyen anchuras numéricas, `IntPtr`/`UIntPtr`, `Box`, `Shared`, `Weak` y `Mutex`.
- `Int` es i64 fijo, `UInt` es u64 fijo, `Float` es f64, y `IntPtr`/`UIntPtr` dependen del target.
- La inferencia de tipos locales y la verificación de ownership no autorizan insertar `Box`, compartir valores, crear locks ni introducir asignaciones silenciosas. `Box[T]` y `Shared[T]` son explícitos; no incorporar `Rc`, `Arc`, `RefCell` ni `RwLock` sin una decisión de diseño aprobada.
- No confundas `String` propietario con `str` prestado. No introduzcas sharing, boxing, conversiones con pérdida ni asignaciones implícitas que cambien ownership, coste observable o ABI.
- No declares un tipo soportado porque aparezca en el parser, typeck o una tabla: exige integración en IR/Resource SSA, layout, Drop, backend y certificación según corresponda.
- Las APIs estándar deben usar tipos que reflejen el dominio; FFI resuelve anchuras y firmas según el target/ABI concreto (por ejemplo, `c_long` no tiene tamaño universal).
- `Shared[T]`/`Weak[T]` son explícitos; no inferir conteo de referencias automáticamente. `Mutex[T]` requiere exclusividad y duración de guards verificadas.



## Política normativa integral de seguridad de memoria

Esta sección es obligatoria para todo agente y prevalece sobre cualquier instrucción ambigua o incompleta. La seguridad de memoria es una propiedad de la semántica de Vega y del pipeline verificado; no se delega al lenguaje del compilador, al backend, al runtime, al sistema operativo ni a sanitizadores.

### 1. Principio de seguridad y rechazo conservador

- Vega solo admite una operación cuando el compilador puede demostrar que respeta los invariantes de tipos, propiedad, préstamos, vidas útiles, límites, aliasing, concurrencia y destrucción.
- Si una prueba no puede establecerse, se rechaza antes de generar código. No sustituir el rechazo por una suposición optimista, cast, puntero genérico, ruta histórica ni fallback.
- Una declaración, anotación, firma ABI, manifiesto o contrato externo expresa una obligación; por sí sola no demuestra que la implementación externa la cumpla.
- Usar en toda la documentación la escala común: **especificado**, **reconocido por frontend**, **representado/verificado en IR/Resource SSA**, **implementado en backend/runtime** (indicando target y subconjunto) y **certificado** por pruebas/CI observados. No presentar una etapa como otra.
- El runtime puede defender invariantes y detectar errores, pero no sustituye la prueba estática ni autoriza operaciones rechazadas por frontend/IR.

### 2. Invariantes obligatorios del modelo de memoria Vega

1. Cada valor propietario vivo tiene identidad única, estable y verificable (OwnerId/ValueId según la capa), ubicación y tipo registrados.
2. Cada asignación, buffer, recurso y elemento dinámico tiene identidad, propietario y estado de inicialización verificables.
3. Un movimiento transfiere un único propietario y deja el origen inaccesible hasta una reinicialización válida.
4. Se rechaza todo uso después de mover, liberar o destruir.
5. No se permiten dobles liberaciones, destrucciones duplicadas, uso después de liberar ni fugas en los caminos que el modelo promete gestionar.
6. Los préstamos compartidos y mutables respetan exclusividad, aliasing y duración; no puede existir una combinación incompatible.
7. Los préstamos terminan según liveness/último uso y análisis de flujo de control, no mediante heurísticas que fallen en ramas, bucles o llamadas indirectas.
8. Los campos parcialmente movidos tienen estado individual; reinicializarlos no revive otros campos movidos.
9. Las proyecciones de campos, variantes y payloads tienen padre existente, tipado, propietario cuando corresponda, binding inequívoco e identidad determinista.
10. Las vistas str, Slice y equivalentes no sobreviven a su origen; no se almacenan ni retornan fuera de las reglas from especificadas.
11. List, Map y demás colecciones rastrean elementos reales, identidad dinámica, inicialización, movimientos, alias y destrucción; no basta instrumentar valores ficticios.
12. Todo acceso indexado o por rango valida límites, overflow, longitud, capacidad y validez de la asignación.
13. Layouts respetan tamaño, alineamiento, padding, offsets, variantes y ABI del target concreto. Rechazar layouts ambiguos, recursión por valor no soportada y tamaños genéricos no especializados.
14. La destrucción ocurre exactamente una vez en cada camino aplicable, incluidos return, error, propagación ?, break/continue, ramas, bucles, panic/unwind y cancelación async cuando estén soportados.
15. La concurrencia respeta Send/Shared/Weak/Mutex y exclusividad; no hay data races ni acceso mutable concurrente no sincronizado.
16. Errores de asignación e inicialización parcial conservan un estado de propiedad/destrucción coherente.
17. Si un invariante no está implementado para una construcción, esa construcción permanece rechazada.

### 3. IR verificada como autoridad semántica única

- La IR verificada representa explícitamente tipos, ValueId, OwnerId, slots/asignaciones, propietarios, proyecciones, inicialización, movimientos, préstamos, CFG, operaciones reales de colecciones, transferencias, errores y destrucciones.
- Resource SSA, CFG de ownership, low-level SSA, layouts y planes Drop conservan identidades y contratos hasta sus consumidores. Verificar y luego descartar el resultado no satisface esta regla.
- Los consumidores reciben el mismo modelo canónico verificado, o una transformación cuya equivalencia se verifica explícitamente. No regenerar identidades independientemente ni confiar en un objeto sustituido o mutado después de verificarlo.
- Cada transformación entre IR preserva y vuelve a comprobar los invariantes relevantes.
- C y ASM consumen la misma semántica verificada y los mismos contratos de propiedad/destrucción. Una diferencia de representación no autoriza diferencias semánticas.
- Ningún camino de compilación, optimización, CLI, generación o ejecución puede omitir el gate de verificación.
- Si un backend aún no implementa una operación, la rechaza explícitamente antes de emitir código. No genera código aproximado ni hace fallback.
- Manifiestos e instrumentación son evidencia auxiliar; no sustituyen la implementación real de movimientos, préstamos, acceso, Drop y runtime.

### 4. Requisitos obligatorios del backend C

- Preservar exactamente las decisiones verificadas de propiedad, movimiento, préstamo, inicialización, límites y destrucción.
- No reconstruir OwnerId ni inferir propiedad por nombres, tipos C, direcciones o convenciones implícitas.
- Evitar punteros colgantes, uso después de mover/liberar, dobles liberaciones, lecturas no inicializadas, overflow, accesos fuera de límites y violaciones de alineamiento.
- Respetar tamaño, capacidad, longitud, layout y alineamiento; validar cálculos de bytes y conversiones antes de aritmética de punteros.
- Conectar Drop glue verificado con liberaciones reales del runtime y probar exactamente una destrucción en todos los caminos.
- Comprobar fallos de asignación y mantener estado válido si reserva o inicialización falla.
- No habilitar structs, enums, recursos, colecciones ni vistas solo porque puedan representarse en C: exigir lowering completo y pruebas end-to-end.
- Compilar correctamente no demuestra seguridad semántica. Ejecutar pruebas sobre C producido y comparar resultados con el modelo/otros backends.

### 5. Requisitos obligatorios del backend ASM

- Respetar los mismos OwnerId, movimientos, préstamos, inicialización, límites, layouts, ABI y planes Drop que la IR verificada.
- Respetar calling convention, registros preservados, stack alignment, offsets, tamaños y reglas de retorno del perfil ABI seleccionado.
- No usar direcciones, enteros o registros como sustitutos no tipados de recursos Vega para eludir el verificador.
- No omitir destructores, checks de límites, transferencias o limpieza.
- Si el lowering nativo no existe o no está certificado, rechazar antes de emitir ASM.
- Prohibido fallback oculto a C o a una ruta histórica que no consuma el mismo contrato.
- Declarar paridad C/ASM solo para el subconjunto probado diferencialmente.

### 6. Frontera de confianza para bibliotecas externas

- Toda biblioteca externa, runtime externo, callback, plugin nativo y código FFI es una frontera de confianza, incluso si está escrito en Rust seguro.
- Firma compatible, documentación, const, anotación read, manifiesto o contrato no prueban el comportamiento real.
- Todo contrato externo declara firma completa, representación, modos read/mut/own, receptor, alias permitidos, duración, retención/escape de punteros, callbacks, tamaños/capacidades, ownership de retornos, destructor, errores, concurrencia y fallos.
- No asumir que una función externa solo lee, no retiene punteros, no modifica memoria, libera correctamente o es thread-safe.
- Ningún puntero/view prestado puede escapar de su duración. Si la biblioteca puede retenerlo, exigir transferencia de ownership contractual o handle/copia estable; si no se demuestra, rechazar.
- mut exige exclusividad real durante la llamada y cualquier retención autorizada. own transfiere un único dueño y define quién destruye en éxito, error y callback.
- Validar puntero, longitud, capacidad, overflow, alineamiento y duración de buffers. Puntero no nulo no demuestra asignación válida.
- Versionar y auditar contratos y ligarlos a la versión/build real cuando sea posible. No whitelists por nombre ni contratos implícitos.
- Contrato ausente, ambiguo, incompatible o no verificable implica rechazo en compilación.
- FFI in-process no es sandbox. Para código no confiable que requiera aislamiento, usar frontera de proceso con protocolo y límites de recursos validados.

### 7. Reglas específicas para FFI C

- Usar representaciones ABI C explícitas y verificadas para target/toolchain.
- const T* no prueba que la función no modifique mediante alias ni que no conserve el puntero.
- read solo cruza como vista ABI cuya duración y no-retención estén justificadas; read String requiere vista explícita (por ejemplo lg_str_view), nunca metadatos internos de propiedad.
- No transferir recursos propietarios como read; todo retorno de memoria especifica allocator, ownership y destructor compatible.
- Funciones de creación/destrucción forman pares contractuales; nunca liberar con allocator distinto del que reservó.
- Auditar callbacks, reentrancia, retención de context pointers, hilos, errores y retornos parciales.
- Nunca inferir seguridad por nombre de función o cabecera C aislada.

### 8. Reglas específicas para FFI Rust

- Respetar docs/FFI_ABI.md y el subconjunto realmente implementado; no ampliar soporte por analogía.
- Usar la frontera ABI y backend Rust explícitamente implementados. No fingir que Rust ABI es estable entre toolchains ni enlazar artefactos incompatibles.
- Para interoperabilidad C-compatible, preferir repr(C) y handles opacos; no exponer layouts privados de String, Vec, referencias, traits o tipos sin ABI estable.
- No fabricar/reconstruir referencias Rust desde punteros. &T/&mut T solo se crean en Rust bajo invariantes demostrables de validez, duración y exclusividad.
- read/mut/own se traducen según el contrato real (por ejemplo &T/&mut T/move en la ruta Rust nativa soportada); String, str, Result, Option y tipos anidados requieren tratamiento tipado y pruebas.
- Drop se ejecuta en el lado propietario y con allocator correcto. Handles opacos tienen ciclo de vida explícito.
- Auditar todo unsafe del adaptador/crate: punteros, aliasing, inicialización, tamaño, alineamiento, lifetime, Send/Sync, callbacks y unwind.
- No cruzar panic/unwind por ABI que no lo soporte ni convertir panic en error Vega sin mecanismo explícito y probado.
- Genéricos, async, vistas, tipos o combinaciones no soportadas por manifiesto/backend se rechazan.
- Fijar/verificar target, toolchain, Cargo.lock, configuración/flags y dependencias locales; Cargo.lock no fija por sí solo contenido de dependencias path.

### 9. Asignadores, buffers, colecciones y runtime

- Todos los asignadores se integran al modelo de recursos; no crean rutas paralelas que eviten OwnerId.
- Registrar por recurso identidad, propietario, tipo, tamaño, alineamiento, capacidad, inicialización, allocator/deallocator compatible y estado de destrucción.
- Comprobar overflow antes de calcular tamaños, multiplicaciones, offsets o rangos.
- Buffers no se exponen después de liberar, mover o invalidar almacenamiento; toda vista queda limitada por el préstamo que la respalda.
- List/Map actualizan identidad y propiedad en insert, replace, remove, move, clone permitido, resize, reallocation, iteración y destrucción.
- Reallocation invalida o actualiza verificablemente las vistas/alias afectados.
- Drop glue recursivo y especializado opera sobre recursos reales, no solo contadores o valores instrumentados.
- Cubrir transferencias caller/callee, retornos, errores, destrucción anidada, panic/unwind y cancelación async cuando estén habilitados.
- Rechazar tipos/layouts/operaciones sin plan completo de asignación y destrucción.

### 10. Pruebas y certificación obligatorias

Cada cambio de memoria, ownership, préstamos, IR, backend, runtime, FFI, colecciones o concurrencia incluye pruebas positivas y negativas adecuadas:

- Uso después de mover/liberar, doble liberación, referencias colgantes y lecturas no inicializadas.
- Alias directos/indirectos, préstamos entre ramas, bucles, llamadas indirectas y último uso.
- Movimientos parciales, reinicialización, variantes y payloads.
- List/Map con elementos reales, IDs dinámicos, resize/reallocation, remove/replace y Drop anidado.
- Índices/rangos fuera de límites, overflow, alineamiento y fallos de asignación.
- Destrucción exactamente una vez en todos los caminos, incluidos retornos, propagación de errores, loops y salidas anticipadas.
- Transferencias entre funciones, argumentos own, retornos y destructores.
- FFI: contratos ausentes/ambiguos/incompatibles, retención de punteros, callbacks, buffers, allocator mismatch, reentrancia y concurrencia.
- Programas seguros generados se aceptan y programas inseguros generados se rechazan antes de emitir código.
- Oráculos independientes para movimientos, préstamos, identidad y destrucción; no reutilizar como oráculo el mismo algoritmo bajo prueba.
- Reducir cada fallo y conservarlo como regresión permanente.
- Ejecutar C y ASM sobre el mismo corpus admitido y comparar salida, exit code y efectos observables.
- ASan/UBSan para C/runtime y TSan para concurrencia donde el entorno lo soporte. Sanitizadores complementan; no sustituyen la prueba estática ni certifican bibliotecas arbitrarias.
- Probar adaptadores FFI con bibliotecas reales y fixtures controlados incorrectos/maliciosos; contratos falsos o incompatibles deben rechazarse.
- No retirar, saltar ni debilitar pruebas para lograr CI verde.

### 11. Límites explícitos de las garantías

- Vega puede garantizar que el código generado y los adaptadores bajo su control respeten invariantes verificados dentro del modelo y targets certificados.
- Una declaración no demuestra que una biblioteca binaria arbitraria, defectuosa o maliciosa cumpla su contrato. Se requiere auditoría, pruebas de conformidad, aislamiento o rechazo.
- ASan, UBSan, TSan, tests y revisión reducen riesgo y detectan clases de fallos; no demuestran matemáticamente ausencia de todos los errores.
- No describir FFI in-process como sandbox ni afirmar seguridad absoluta de código externo no auditado.
- Toda limitación conocida se documenta junto al contrato y se refleja en el checker: capacidad no certificada significa operación no habilitada.

### 12. Gate de CI y disciplina de trabajo para agentes

- Mantener quality como gate obligatorio; no modificar protecciones de rama sin autorización.
- Ejecutar formato, check/build, Clippy con warnings como errores, tests unitarios/integración, ejemplos y pruebas de seguridad exigidas por workflows.
- Si CI falla, corregir en la misma rama/PR de la tarea activa y volver a ejecutar pipeline completo. No abrir PR duplicados.
- No trabajar directamente sobre main, no fusionar ni cerrar PR sin autorización y respetar dependencias entre ramas/PR.
- Ningún archivo de código fuente de primera parte puede superar 300 líneas lógicas de código, inclusive. La regla cubre Rust, C/C++, headers, ASM, Python, Shell, JavaScript/TypeScript, Vega, ejemplos, tests, fixtures, scripts, templates y código generado de primera parte mantenido en el repositorio. Reporta también las líneas físicas por separado. Ejecuta `python3 tests/architecture/test_source_line_limit.py`; CI exige ese control en `quality`. No omitas ni justifiques archivos largos para hacer pasar el gate: divídelos por responsabilidad conservando implementación y pruebas.
- El control solo excluye outputs temporales de build y cachés explícitamente enumerados y justificados en `tests/architecture/test_source_line_limit.py`, binarios y dependencias de terceros vendorizadas que se comprueben sin modificaciones. No excluyas directorios enteros de código del proyecto; cualquier nueva excepción debe ser puntual, explícita y justificada.
- No iniciar el siguiente punto de una fase hasta que el activo esté implementado, conectado a producción, documentado, probado positiva y negativamente, auditado y con CI verde.
- La entrega indica rama/PR, archivos, commit, pruebas realmente ejecutadas, resultados CI y limitaciones pendientes. Nunca afirmar una prueba o garantía sin evidencia observable.


### Catálogo ampliado de tipos y estructuras de datos

- Consultar `docs/tipos.md` para el catálogo numérico ampliado y `docs/coleciones_estructuras.md` para colecciones, estructuras, tensores, Unicode y autodiferenciación.
- Tratar cada entrada nueva como planificada hasta que exista una decisión normativa, implementación completa y certificación. No habilitar sintaxis ni afirmar soporte solo por documentarla.
- No renombrar los tipos vigentes: `List`, `Map`, `Set`, `SortedMap`, `SortedSet` y `Deque`. Los nombres Vec/HashMap/BTreeMap/VecDeque son referencias o posibles alias futuros, no sustituciones aprobadas.
- Preservar las decisiones actuales: `String` propietario/`str` prestado; `Shared[T]`/`Weak[T]` explícitos; `Mutex[T]`; sin `Rc`, `Arc`, `RefCell`, `RwLock` ni `unsafe` en v0.
- Nuevas familias numéricas deben fijar overflow, redondeo, precisión, layout y conversiones. Las colecciones y tensores deben modelar IDs de asignación/elemento, vistas, reallocation y Drop en Resource SSA.
- Ninguna entrada de esos catálogos altera el orden de PR #10 ni autoriza a cambiar IR, ownership, runtime, backends o criterios de certificación vigentes.


- Para el contrato funcional por tipo, las operaciones, restricciones y combinaciones genéricas, consultar `docs/contratos_tipos.md`; no inferir que una API está implementada solo porque figure allí.

## Fórmulas nativas, unidades y análisis dimensional

- La arquitectura, las etapas y los límites del subsistema están especificados en [docs/formulas_nativas.md](docs/formulas_nativas.md). Leerlo antes de modificar lexer/parser, typeck, catálogo, Verified IR, Resource SSA o backends para esta capacidad.
- Las fórmulas del catálogo se escribirán en Vega desde su primera versión; no se implementará una función Rust distinta por cada fórmula ni se codificará el catálogo como lógica Rust.
- Mientras el compilador se implemente en Rust, Rust contendrá únicamente la infraestructura necesaria para analizar dimensiones/unidades, validar definiciones Vega, cargar el catálogo embebido y bajar fórmulas verificadas a la IR común. Esto es una etapa de implementación del compilador, no el lenguaje final ni una dependencia de ejecución obligatoria de los programas Vega.
- Los archivos de catálogo Vega se incorporarán como datos/recursos del compilador (por ejemplo, mediante `include_str!`) y se analizarán/verificarán con el frontend existente. Agregar una fórmula al catálogo no debe exigir modificar código Rust.
- En la futura etapa de self-hosting, cuando el compilador Vega pueda compilarse a sí mismo, la infraestructura del compilador podrá migrarse/reimplementarse en Vega conservando las mismas reglas y pruebas. No iniciar self-hosting ni alterar su prioridad por este diseño.
- Las unidades y dimensiones se comprueban antes del lowering. Las fórmulas verificadas se convierten en operaciones ordinarias de la Verified IR/Resource SSA existente; C y ASM deben consumir esa misma semántica verificada. No crear un backend matemático paralelo ni reconstruir reglas desde AST en un backend.
- El soporte de una fórmula o unidad no se considera implementado por aparecer en documentación o catálogo: requiere parser/typeck, verificación dimensional, lowering, ejecución C/ASM donde corresponda y pruebas positivas/negativas. Mantener rechazo conservador cuando falte soporte.
