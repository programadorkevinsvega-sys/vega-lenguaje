# Arquitectura del compilador Vega

> **Decisión arquitectónica aprobada.** Este documento define la arquitectura objetivo y sus invariantes. Distingue expresamente el diseño aprobado de las partes que ya están implementadas.

El mapa de los módulos Rust actualmente observados y el avance verificable de su reorganización están en [ARCHITECTURE.md](ARCHITECTURE.md) y [REFACTORING_ARCHITECTURE_PROGRESS.md](REFACTORING_ARCHITECTURE_PROGRESS.md). Esos documentos no sustituyen esta arquitectura normativa ni convierten tareas pendientes en capacidades implementadas.

La decisión formal aprobada y diferida hasta el cierre real de P0 está en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md); su semántica y roadmap son [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) y [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). VFV se conectará a las IR y transformaciones existentes; no agrega otra semántica ni reemplaza la arquitectura descrita aquí.

La experiencia de diagnóstico y consulta para humanos/agentes está aprobada como extensión transversal posterior a P0. Su diseño, schema y roadmap están en [EXPERIENCIA_DESARROLLADOR_AGENTES.md](EXPERIENCIA_DESARROLLADOR_AGENTES.md), [DIAGNOSTICOS_Y_EXPLICACIONES.md](DIAGNOSTICOS_Y_EXPLICACIONES.md), [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md) y [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md). Todos los adaptadores reutilizarán la arquitectura y semántica de este compilador; no agregan otro frontend.

Las ampliaciones aprobadas para servicios IA/LSP/MCP, paralelismo y hardware, y Verified Bootstrap se conectan a esta arquitectura en [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md), [COMPUTACION_PARALELA_VEGA.md](COMPUTACION_PARALELA_VEGA.md), [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md), [VEGA_VERIFIED_BOOTSTRAP.md](VEGA_VERIFIED_BOOTSTRAP.md) y [VEGA_TRUST_CHAIN.md](VEGA_TRUST_CHAIN.md). Usan el frontend y las IR canónicas; no agregan un pipeline semántico paralelo.

## Política de implementación inicial

La implementación actual del compilador y del tooling host permanece en Rust. La migración progresiva a Vega es una meta posterior condicionada por equivalencia, pruebas y Verified Bootstrap; LSP/MCP pueden permanecer en Rust y Lean 4 es el kernel inicial de VFV. La política completa está en [IMPLEMENTATION_LANGUAGE_POLICY.md](IMPLEMENTATION_LANGUAGE_POLICY.md).

## Estado real de desacoplamiento

Los backends consumen bundles verificables autocontenidos, sin consultar AST/expresiones frontend para decidir layout, Drop, ownership o soporte. La ruta productiva llama `ir_lowering::lower_for_backend`, que coteja cada función bajada con su fuente y hechos de typeck/ownership y entrega un `LoweredFrontendModule` con campos privados; el lowering interno produce `FrontendModule`. `verified_ir` valida los contratos frontend/CFG y la IR escalar sin depender de Resource IR. El pipeline baja y valida Resource SSA en `resource_ir`, `ir_pipeline::attach_runtime_instances` coordina la verificación requerida y adjunta las instancias runtime derivadas de las especializaciones, y luego se baja Resource low-level desde Resource SSA. `VerifiedBackendModule::lower_and_verify` exige el wrapper de lowering, vuelve a validar el frontend/Resource y `verified_backend::verify_resource_bundle` exige que el low-level sea exactamente el derivado canónico antes de emitir. El bundle no conserva un snapshot frontend. Sigue pendiente una demostración formal frontend→Resource SSA; la nueva relación estructural y sus tests son validación ejecutable, no prueba matemática.

## 1. Decisión principal

Vega tendrá **un solo lenguaje, una sola semántica y un solo frontend**, que producirá una **IR intermedia verificada de Vega**. Los backends C y ASM serán independientes entre sí y consumirán esa IR.

La selección del backend cambia únicamente la estrategia de generación y el toolchain de destino. No cambia el significado del programa, las reglas del sistema de tipos ni las garantías de ownership, préstamos, lifetimes o seguridad.

## 2. Arquitectura aprobada

```text
                         Código fuente Vega
                                  |
                                  v
                         Frontend común
              Lexer · Parser · Resolución de nombres
                 Tipos · Ownership · Préstamos
                       Lifetimes · Seguridad
                                  |
                                  v
                    IR intermedia verificada
                              de Vega
          Tipos explícitos · Movimientos · Préstamos
          Liberaciones · Inicialización · Flujo de control
                                  |
                    +-------------+-------------+
                    |                           |
                    v                           v
                Backend C                  Backend ASM
             Generador C             Generador de instrucciones
                    |                    nativas por target
                    v                           |
               GCC / Clang                Ensamblador
                    |                           |
                    v                           v
              Binario nativo               Binario nativo
```

Los dos backends reciben la misma representación semántica verificada. El backend ASM **no** genera C ni utiliza el backend C como paso intermedio. El backend C genera C y delega la compilación/enlace en GCC o Clang.

## 3. Responsabilidades por capa

### 3.1 Frontend común

El frontend es la única autoridad sobre la semántica del lenguaje. Incluye:

- Lexer y parser.
- Resolución de nombres, módulos y símbolos.
- Sistema de tipos y comprobación de contratos.
- Análisis de ownership y movimientos.
- Análisis de préstamos, aliasing y lifetimes.
- Análisis de inicialización y flujo de control.
- Reglas de seguridad y validación semántica.

No se permiten verificadores paralelos que interpreten de forma diferente las mismas reglas para C y ASM. Un backend no puede aceptar un programa que el frontend haya rechazado por razones semánticas o de seguridad.

### 3.2 IR intermedia verificada de Vega

La IR es el contrato entre el frontend y los backends. No es C, no es ensamblador y no está ligada a una CPU concreta.

La representación deberá conservar, de forma explícita y comprobable, al menos:

- Tipos concretos y sus layouts validados cuando sean necesarios.
- Operaciones, valores y efectos con semántica definida.
- Bloques básicos, terminadores y flujo de control.
- Estado de inicialización y movimientos, incluidos los movimientos parciales de campos.
- Origen, alcance y exclusividad de préstamos.
- Puntos de finalización de préstamos y reglas de lifetimes.
- Destrucción/liberación de recursos y limpieza en todas las salidas de alcance, función y flujo de error.
- Orden de evaluación y semántica de llamadas.
- Comprobaciones de límites y demás operaciones que sean necesarias para mantener las garantías del lenguaje.
- Contratos y modos de ownership de las llamadas externas que hayan sido verificadas.

La lista es un contrato de diseño, no una afirmación de que todos esos nodos ya existan en el código actual. La especificación detallada de cada instrucción deberá acompañarse de invariantes y pruebas.

### 3.3 Verificador de IR

La IR deberá pasar un verificador independiente antes de ser entregada a cualquier backend. El verificador comprobará, como mínimo:

- Coherencia de tipos y firmas.
- Validez de referencias a bloques, valores y variables.
- Reglas de definición y uso de valores.
- Estados válidos de inicialización y movimiento.
- Compatibilidad de préstamos y aliasing.
- Dominancia y coherencia del flujo de control cuando aplique.
- Presencia y orden de las liberaciones/destructores requeridos.
- Correspondencia entre contratos de llamadas y argumentos.
- Ausencia de operaciones cuya semántica no esté definida.

Los backends podrán comprobar adicionalmente que soportan el target, ABI y las instrucciones de IR recibidas. Esa validación de capacidades no sustituye al verificador semántico ni puede relajar sus reglas.

Una IR inválida es un error interno del compilador; no debe producirse código nativo. Una operación válida para el lenguaje pero aún no implementada por el backend elegido debe rechazarse explícitamente con un diagnóstico de capacidad no soportada.

### 3.4 Backend C

Consume la IR verificada y genera código C. GCC o Clang compilan y enlazan el resultado para obtener el binario nativo.

El backend C no decide ownership, préstamos ni lifetimes. Su obligación es materializar fielmente las operaciones y limpiezas indicadas por la IR, sin omitir comprobaciones o destructores.

### 3.5 Backend ASM

Consume la misma IR verificada y genera instrucciones nativas para un target y ABI concretos. El ensamblador y el enlazador producen el objeto y el binario nativo.

ASM no puede traducir a C, delegar silenciosamente en el backend C ni inventar representaciones para tipos que no entienda. Cada target tendrá sus propias reglas de registros, llamadas, alineación, stack frame, secciones, relocaciones y enlace; esas reglas pertenecen al backend y no cambian la semántica de Vega.

## 4. Invariantes no negociables

1. **Una semántica:** C y ASM implementan exactamente las mismas reglas del lenguaje.
2. **Un frontend:** el análisis semántico y de seguridad no se duplica por backend.
3. **Una IR verificada:** ambos backends consumen la misma IR semántica como arquitectura final.
4. **Sin pérdida de ownership:** movimientos, préstamos, lifetimes y destrucción deben llegar a la IR y reflejarse en el código emitido.
5. **Sin fallback oculto:** un backend que no soporte una operación debe fallar explícitamente; nunca cambiar al otro backend por debajo.
6. **Sin degradación de tipos:** no convertir tipos desconocidos, propietarios o referencias en enteros o punteros genéricos para evitar rechazos.
7. **Independencia:** el backend ASM no depende del código generado por C ni de la implementación interna del backend C.
8. **Equivalencia comprobable:** las pruebas comparan comportamiento C/ASM en el subconjunto común, además de comprobar por separado los diagnósticos negativos.
9. **Targets explícitos:** cada backend declara y valida sus targets, ABI y toolchains soportados.
10. **Self-hosting separado:** esta arquitectura no implica ni autoriza que Vega se compile a sí mismo en esta etapa.

## 5. Estado actual y migración hacia la arquitectura

La arquitectura anterior es el destino aprobado; **no describe todavía el estado completo del código**.

En el estado actual del proyecto:

- El frontend común ejecuta lexer, parser, resolución, typeck/contratos y ownership antes de cualquier generación.
- \`src/typeck.rs\` entrega al lowering los tipos resueltos de expresiones, tipos esperados de argumentos, tipos concretos de variables y clasificaciones \`Copy/Owned\`. Las identidades de nodos AST usadas para asociar esos hechos son claves efímeras de una compilación; no se serializan ni salen del lowering.
- \`src/checker.rs\` entrega los modos de acceso comprobados (\`read/mut/own\`) de las expresiones y constancia de las funciones cuyos cuerpos analizó sin errores.
- \`src/ir_lowering.rs\` transforma el AST y esos hechos en un \`FrontendModule\` independiente: IDs locales/expresión, tipos, firmas de parámetros, modos esperados en llamadas, expresiones tipadas, asignaciones, retornos, ramas, bucles, patrones y metadata de genéricos/async/atributos/\`from\`.
- La compilación normal verifica el frontend y el pipeline Resource tipado antes de cualquier generación C, ASM, Rust o cabecera FFI. Si el lowering o la verificación falla, el proceso termina y no se ejecuta ningún generador.
- \`src/verified_ir.rs\` sigue siendo independiente del AST, de Resource SSA y de los generadores. Verifica el módulo frontend tipado, sus contratos/CFG y la IR escalar; la validación Resource pertenece a \`resource_ir\`, y su compatibilidad con Resource low-level se comprueba en la integración \`verified_backend\`.

Hay que distinguir el progreso del CFG frontend de la IR low-level SSA:

- El \`FrontendModule\` producido por el lowering contiene expresiones tipadas, operaciones ejecutables (\`Declare\`, \`AssignLocal\`, \`AssignPlace\`, \`Evaluate\`) y un CFG de ownership por función.
- Cada bloque del CFG conserva una sola secuencia ordenada de `OwnershipInstruction::Event` y `OwnershipInstruction::Operation`, más su terminador para ramas, bucles, patrones y salidas. El verificador reconstruye el CFG esperado y procesa los eventos en orden, comprobando estados por proyección, préstamos, uniones y caminos de limpieza.
- C y ASM de producción consumen un `VerifiedBackendModule` construido después del gate común de typeck/ownership e IR verificada. La ruta escalar usa SSA low-level desacoplada del AST; la ruta de recursos usa `ResourceLowLevelModule`, cuyas variantes explícitas preservan operaciones, identidades y CFG de Resource SSA y cuya metadata tipada procede del snapshot verificado enlazado. Las variantes compartidas no significan que ambos backends implementen cada operación: cada uno rechaza lo que no tiene lowering nativo.
- El backend C consume la `ResourceSsaModule` canónica para `String`, `Result` en especializaciones concretas, `List` y especializaciones recursivas concretas de `Map`; los tipos y operaciones exactos están enumerados en `BACKENDS_C_ASM.md`. No recibe el AST en su API de producción. ASM tiene SSA escalar propia del bundle y emisores Resource nativos para `String` y `Map`, cada uno con subset menor y rechazos explícitos. Ninguno convierte la entrada a C ni hace fallback.
- La IR low-level SSA general de `ScalarLowLevelModule.functions` sigue sin llenarse desde programas fuente. Esto no describe la entrada real de los emisores: la SSA escalar low-level y `ResourceLowLevelModule` sí llegan en el bundle verificado a C/ASM. El frontend conserva CFG y hechos fuente para validación/enlace, no como API semántica que el emisor C consulte.

El CFG v0 modela proyecciones de campos y payloads de variantes, movimientos parciales, uniones y análisis de liveness con punto fijo. `FrontendModule.layouts` conserva los layouts de structs, enums y tipos externos; el verificador comprueba su forma y materializa tamaños, alineaciones y offsets para x86-64 Linux/System V. `DropGluePlan` genera el grafo recursivo por tipo/variante y el verificador exige un plan para cada evento Drop. Hay pruebas instrumentadas y un probe C compilado/ejecutado que cuenta llamadas reales. Los opacos Rust nativos conservan su destructor Rust, pero no reciben un layout C inventado. El builtin de red `Request` también entra al registro con cuatro campos `String` y glue recursivo; `Listener` y `Conn` conservan su representación de handles del runtime.

El glue de producción está conectado a los subconjuntos String de C/ASM, a los subsets de List/Result C y a especializaciones concretas de Map en C/ASM. Esto no implica soporte universal de colecciones ni de todos los layouts/recursos. Siguen pendientes la especialización genérica completa, la integración de otros contenedores/FFI en runtime y la certificación de exactamente una destrucción en todos los caminos del CFG. `Future[T]` queda identificado como Drop diferido hasta el lowering de su state machine; no se inventa layout físico ni destructor ejecutable.

La transición se hará por etapas pequeñas y verificables:

1. **Lowering frontend y gate obligatorio:** implementados.
2. **CFG, operaciones y eventos de ownership:** implementada la secuencia ordenada y la unión conservadora de préstamos persistentes por titular/modo. Sigue pendiente endurecer ramas anidadas, patrones, loops y caminos de terminación, además de las pruebas exhaustivas.
3. **Layouts y Drop glue verificados:** implementados los descriptores fuente, el cálculo x86-64, los planes recursivos, el ejecutor instrumentable y el probe C ejecutado. Pendientes especialización genérica completa, runtime de producción y cobertura exactly-once de todos los caminos.
4. **Ampliar ASM desde las entradas verificadas:** escalares Copy en SSA low-level y subconjuntos nativos Resource de String/Map están conectados. Quedan operaciones Resource sin lowering ASM, `for`, `match`, otros recursos y tipos compuestos.
5. **Ampliar el backend C desde Resource SSA:** extender la cobertura sin reducir el subconjunto actual ni omitir operaciones y eventos verificados.
6. **Consolidar consumidores:** las rutas escalar y Resource ya forman parte del bundle verificado compartido, pero mantienen contratos de representación distintos; unificar su semántica y demostrar paridad por familias de características sigue pendiente.



No es necesario modificar ni reutilizar el generador C para ampliar el backend ASM. La representación de operaciones Resource ya es común y verificada; falta ampliar sus lowerings y demostrar paridad por subconjuntos.


## 6. Pruebas y criterios de aceptación

Cada instrucción o familia de instrucciones de IR debe incluir:

- Pruebas de construcción y validación de IR.
- Pruebas negativas de IR mal tipada, flujo inválido o ownership inconsistente.
- Pruebas de generación de C y ejecución mediante GCC/Clang.
- Pruebas de generación ASM, ensamblado, enlace y ejecución en el target declarado.
- Pruebas diferenciales C/ASM para el subconjunto común, comparando salida, resultado y comportamiento de error.
- Pruebas específicas de movimientos, préstamos, liberación exactamente una vez y limpieza en todos los caminos relevantes.
- Diagnósticos claros cuando un backend no soporte una capacidad.

Ninguna prueba diferencial aislada certifica la seguridad global. Las pruebas deben acompañar al verificador de IR y a las pruebas semánticas del frontend.

## 7. Límites de alcance vigentes

- El backend C continúa siendo el predeterminado para programas Vega ordinarios.
- El backend ASM actual continúa limitado a x86-64 Linux/System V/GNU AT&T y al subconjunto implementado.
- La interoperabilidad `extern "Rust"` mantiene su ruta nativa de Cargo/rustc; no se transforma en C ni se mezcla con C/ASM en un mismo programa.
- C++ permanece fuera del alcance hasta una decisión explícita.
- El self-hosting permanece fuera del alcance actual.
