# Instrucciones para agentes de código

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
- Lee y respeta [docs/BACKENDS_C_ASM.md](docs/BACKENDS_C_ASM.md). La implementación inicial ASM es exclusivamente x86-64 Linux/System V/GNU AT&T y un subconjunto escalar. No declarar paridad con todo el backend C.
- La IR tipada inicial la consume ASM. El backend C todavía consume el AST; no afirmar que ambos backends ya comparten una IR hasta portar y probar el C codegen contra la misma IR.
- La IR no puede perder efectos semánticos de ownership, préstamos, movimiento, destrucción, límites o contratos. Los tipos propietarios y vistas se rechazan en ASM hasta disponer de una representación correcta y pruebas de destrucción/aliasing.
- Lee [docs/IR_VEGA_V0.md](docs/IR_VEGA_V0.md) antes de cambiar o consumir la IR. `src/verified_ir.rs` contiene el modelo v0 y su verificador independiente; sus invariantes y límites son explícitos.
- La compilación normal debe ejecutar `ir_lowering::lower` y `verified_ir::verify` después de typeck/ownership y antes de cualquier generador. No añadas una ruta de codegen que omita este gate.
- `TypeFacts` y `OwnershipFacts` son las fuentes de tipos y accesos comprobados del lowering. No deduzcas modos por nombres de funciones, no asumas `read` para contratos desconocidos y no conviertas `Unknown/dyn` a un tipo concreto salvo el `AnyRead` explícito de parámetros polimórficos read.
- Las claves por identidad de Expr en los hechos del frontend son efímeras y solo válidas mientras se utiliza el mismo AST inmutable en esa compilación. No serializarlas ni almacenarlas fuera de ese ámbito.
- El frontend genera `FrontendFunction.ownership_cfg` en `src/ownership_cfg.rs`: CFG real para ramas, bucles, match, break/continue y return; una única secuencia ordenada de `OwnershipInstruction::Event` y `OwnershipInstruction::Operation`; eventos Init/Read/Move/BorrowShared/BorrowMut/EndBorrow/Drop; préstamos con LoanId, origen, titular y IDs alias al unir ramas compatibles; proyecciones Field/VariantField y análisis de caminos a punto fijo. El verificador reconstruye el CFG esperado y valida el orden y el contenido. Este CFG sigue siendo parte de `Module.frontend`, no la IR low-level SSA consumida por los backends.
- `FrontendModule.layouts` y `src/drop_glue.rs` contienen layouts verificados y planes recursivos de Drop. El gate valida layouts concretos x86-64 Linux/System V; los genéricos no especializados no reciben tamaños supuestos y los opacos `extern \"Rust\"` no reciben layout C inventado. `Future[T]` solo conserva un plan `DeferredAsyncFuture` no ejecutable dentro de funciones async hasta que exista el lowering de su state machine; los backends actuales deben seguir rechazándolo. El ejecutor/probe C son tests de conformidad, no codegen de producción. No habilitar structs, enums ni recursos en C/ASM hasta conectar los planes a esos backends y validar liberación exactamente una vez por todos los caminos.
- Cada expresión propietaria que no sea un lugar obtiene un slot temporal oculto `ValueId -> LocalId`. El CFG registra su inicialización, el movimiento hacia el binding/retorno o el `Drop` al finalizar la expresión/ámbito. Las expresiones `?` sobre `Option`/`Result` generan bloques `Try(success,error)` y una salida `Propagate` en la rama de error, con préstamos temporales finalizados y limpieza explícita antes de salir.
- La nueva verificación complementa, no sustituye, al checker de ownership AST. Mantén las dos barreras hasta que la IR low-level y ambos backends consuman el mismo contrato probado.
- Los backends C/ASM/Rust siguen consumiendo sus entradas históricas después del gate; no afirmar que ya generan desde la IR común. No retirar ni modificar el codegen C como parte de cada ampliación del backend ASM.
- No ampliar el lowering para campos, movimientos parciales, vistas retornadas, genéricos o recursos complejos sin extender antes la IR, su verificador y las pruebas positivas/negativas correspondientes.
- No representar tipos Vega desconocidos, referencias ni recursos mediante enteros o punteros genéricos para evitar un rechazo. No omitir destructores ni comprobaciones.
- Añadir fixtures diferenciales que compilen y ejecuten el mismo subconjunto en C y ASM y comparen salida/código de salida. Añadir negativos por cada tipo/operación que el ASM no implemente.
- La integración Rust nativa continúa como ruta Cargo/rustc independiente. Sin selección explícita C/ASM, `extern "Rust"` mantiene su ruta actual. No crear programas mixtos C/Rust ni wrappers C para invocar Rust.
- C++ y self-hosting están fuera de esta etapa; no iniciarlos sin una petición explícita.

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
