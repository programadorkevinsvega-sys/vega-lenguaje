# PRD — Implementación integral de tipos en Vega

**Estado:** borrador para aprobación  
**Alcance base:** roadmap maestro de `docs/tipos.md` (fases 1–9).  
**Regla de lectura:** este PRD fija el resultado objetivo. No convierte una capacidad diseñada o presente en código en una capacidad implementada, conectada o certificada.

El estado observado de cada familia, incluido el subset concreto de C/ASM y las brechas actuales de IR/backend, se mantiene en [ESTADO-AVANCE.md](ESTADO-AVANCE.md) y en las fichas enlazadas desde allí. Este PRD conserva los requisitos finales aunque algunas capacidades ya tengan una implementación parcial; no es una tabla de soporte actual.

## 1. Objetivo

Completar el soporte de los tipos aprobados de Vega en Resource SSA y en los backends C y ASM, preservando una sola semántica de tipos, ownership, préstamos, vidas útiles, límites y destrucción. La aceptación de una construcción exige que su semántica pueda verificarse antes de generar código; un backend que no la implemente debe rechazarla explícitamente.

El resultado se considera completo solo tras integrar las familias previstas, demostrar ejecución y rechazo correctos, comparar C y ASM donde ambos admitan el programa y completar la certificación integral definida para cada capacidad.

**Fuentes:** `docs/tipos.md` (“Objetivo”, “Resumen de fases”, “Reglas para aceptar cada fase”); `docs/contratos_tipos.md` (contratos funcionales por familia); `docs/ARQUITECTURA_COMPILADOR.md` (“Decisión principal”, “Invariantes”); `docs/ESPECIFICACION_V0.md`.

## 2. Usuarios

- **INFERRED — Programadores Vega:** escriben programas con tipos habituales y explícitos y esperan diagnósticos antes de generar código cuando una operación no sea segura o no esté soportada.
- **INFERRED — Autores de librerías y APIs:** necesitan contratos tipados y modos de acceso claros para interoperar con código externo, sujetos a los límites ABI documentados.
- **INFERRED — Mantenedores del compilador y runtimes:** necesitan contratos verificables entre frontend, IR, Resource SSA, Drop y backends, junto con pruebas reproducibles.
- **INFERRED — Integradores y responsables de CI:** necesitan distinguir soporte diseñado, implementado, ejecutable y certificado por backend/target.

**Fuentes:** `docs/ESPECIFICACION_V0.md` (tipos, ownership, llamadas y obligaciones); `docs/ARQUITECTURA_COMPILADOR.md`; `docs/CERTIFICACION_INTEGRAL_SEGURIDAD.md`.

## 3. Requisitos funcionales

Cada requisito incluye su origen normativo o de roadmap. Las referencias a fases indican el alcance planificado; no afirman que ya esté implementado.

### Semántica común y pipeline

- **RF-01 — Frontend común.** El compilador debe aplicar lexer, parser, resolución, typeck, contratos, ownership y las verificaciones requeridas antes de ejecutar cualquier generador. **Origen:** `ESPECIFICACION_V0.md`, §§10–11; `ARQUITECTURA_COMPILADOR.md`, §§3.1 y 5.
- **RF-02 — IR verificada y Resource SSA.** Las operaciones, tipos, identidades, movimientos, préstamos, flujo, layouts y destrucciones necesarios deben conservarse y verificarse antes del codegen. La entrada verificada debe ser la autoridad semántica de sus consumidores; verificar y luego descartar el resultado no satisface el requisito. **Origen:** `IR_VEGA_V0.md`; `RESOURCE_SSA_OWNER_MODEL.md`; `ARQUITECTURA_COMPILADOR.md`, §§3.2–3.3; `tipos.md`, reglas de aceptación.
- **RF-03 — Sin degradación ni fallback.** C y ASM no pueden inferir contratos por nombre, inventar representaciones genéricas, reconstruir ownership desde AST ni hacer fallback entre backends. Una operación sin lowering verificado para el backend seleccionado debe fallar antes de emitir código. **Origen:** `BACKENDS_C_ASM.md`; `ESPECIFICACION_V0.md`; `ARQUITECTURA_COMPILADOR.md`; `tipos.md`.
- **RF-04 — Tipos y conversiones escalares.** Implementar los escalares aprobados (Int, UInt, Float, Bool, Char, Unit, Never y anchuras explícitas) con identidad/alias, representación, operaciones, conversiones exactas, overflow, layout y ABI definidos por target. C y ASM deben observar la misma semántica, incluidos errores y límites. Los contratos numéricos fijan que Int/Int64, UInt/UInt64 y Float/Float64 son aliases exactos; mientras typeck no normalice esa identidad, la discrepancia no constituye semántica alternativa. **Origen:** `tipos.md`, fases 2 y contrato numérico; `contratos_tipos.md`, §§2.1–2.9 y 12.2; `ESPECIFICACION_V0.md`, §§3.1 y 10.
- **RF-05 — Agregados y layouts.** Struct, Enum, Tuple y Array deben tener layouts verificados, proyecciones tipadas, estado por campo/variante/elemento, construcción/extracción, movimientos parciales y Drop recursivo donde aplique. **Origen:** `tipos.md`, fase 3; `ESPECIFICACION_V0.md`, §§3.2 y 4.4; `IR_VEGA_V0.md`.
- **RF-06 — Genéricos y traits.** Las instancias concretas y sus constraints deben resolverse y especializarse en IR y backends, conservando firmas, modos, layout, ownership y Drop. **Origen:** `tipos.md`, fase 4; `ESPECIFICACION_V0.md`, §§3.4–3.5.
- **RF-07 — Option y Result.** Implementar variantes/payloads, operaciones, match exhaustivo, movimientos, Drop del payload activo, propagación `?` y conversión de errores `From` conforme a tipos y contratos compatibles. **Origen:** `tipos.md`, fase 5; `ESPECIFICACION_V0.md`, §3.6 y §4.
- **RF-08 — Colecciones dinámicas.** Implementar List, Map, Set, SortedMap, SortedSet y Deque con operaciones documentadas, identidades dinámicas por elemento/entrada, capacidad/longitud, límites, movimientos y destrucción recursiva. Orden, Eq y Hash deben estar definidos según el tipo y colección. Ninguna especialización o subconjunto de Map implica soporte de List genérico o de todas las combinaciones de claves/valores. **Origen:** `tipos.md`, fase 6; `contratos_tipos.md`, §6; `coleciones_estructuras.md`; `RESOURCE_SSA_OWNER_MODEL.md`.
- **RF-09 — Vistas y préstamos.** str y Slice deben ser vistas no propietarias, con origen/LoanId, duración y límites verificados. El análisis debe cubrir último uso, ramas, bucles, parámetros read/mut, retornos `from` y escapes; las vistas no pueden sobrevivir a sus orígenes. **Origen:** `tipos.md`, fase 7; `ESPECIFICACION_V0.md`, §§4.2–4.4; `OWNERSHIP_CFG_V0.md`.
- **RF-10 — Indirección y concurrencia.** Box debe preservar propiedad única y Drop; Shared/Weak deben usar sharing explícito y ciclo de vida correcto; Mutex debe ofrecer exclusividad mediante guards verificados. Transferencias entre hilos requieren Send estructural, ausencia de carreras y destrucción correcta. **Origen:** `tipos.md`, fase 8; `ESPECIFICACION_V0.md`, §§3.1 y 5; `CERTIFICACION_INTEGRAL_SEGURIDAD.md`, §7.
- **RF-11 — Drop y errores de recursos.** Todo recurso dinámico debe mantener identidad, propietario, tamaño/capacidad, inicialización y allocator/deallocator compatible. Los caminos de éxito, error, reemplazo, retorno, `?`, ramas, bucles y salidas anticipadas deben transferir o destruir cada propietario exactamente una vez. **Origen:** `CERTIFICACION_INTEGRAL_SEGURIDAD.md`, §5; `tipos.md`, fases 1, 3, 6 y 8; `IR_VEGA_V0.md`.

### Backends, interoperabilidad y certificación

- **RF-12 — Backend C.** C debe generar desde la entrada verificada/Resource SSA que corresponda, materializar operaciones y Drop, comprobar límites y fallos de asignación y no recurrir al generador AST histórico en producción. **Origen:** `tipos.md`, fases 1–9; `BACKENDS_C_ASM.md`; `ARQUITECTURA_COMPILADOR.md`.
- **RF-13 — Backend ASM.** ASM debe generar nativamente para el perfil documentado (x86-64 Linux/System V/GNU AT&T en el alcance inicial), respetar ABI, layout, stack, ownership y Drop, y rechazar capacidades no implementadas sin traducir a C. **Origen:** `tipos.md`; `BACKENDS_C_ASM.md`; `ESPECIFICACION_V0.md`, §1.1.
- **RF-14 — Equivalencia diferencial.** Para cada subconjunto aceptado por ambos backends, ejecutar fixtures iguales y comparar salida, código de salida, errores controlados y efectos definidos. Mantener negativos para operaciones fuera del subconjunto de cada backend. **Origen:** `tipos.md`, fases 1 y 9; `BACKENDS_C_ASM.md`; `CERTIFICACION_INTEGRAL_SEGURIDAD.md`, §8.
- **RF-15 — FFI con contratos.** Las llamadas externas deben tener firma completa y contrato tipado de modos, retorno y `from` cuando corresponda; ABI, toolchain, target y manifiestos se verifican según el backend. Las capacidades no soportadas se rechazan. **Origen:** `ESPECIFICACION_V0.md`, §§4.5–4.7; `REGLAS_FFI_C.md`; `FFI_ABI.md`; `FFI_C_ABI.md`.
- **RF-16 — Certificación integral.** La certificación debe cubrir contratos, movimientos parciales, vistas/escapes, Drop, fuzzing/reducción, concurrencia Vega y auditoría independiente de aceptados/rechazados. Los oráculos, fixtures y resultados deben permitir identificar qué propiedades cubre la evidencia. **Origen:** `CERTIFICACION_INTEGRAL_SEGURIDAD.md`, §§1–8; `tests/seguridad/README.md`.
- **RF-17 — Estado y límites publicados.** La documentación y los diagnósticos deben separar lo diseñado, lo implementado, lo conectado a producción y lo certificado; declarar por backend, target y combinación los límites vigentes. **Origen:** `ESPECIFICACION_V0.md`, §§9–11; `ARQUITECTURA_COMPILADOR.md`, §§5 y 7; `BACKENDS_C_ASM.md`.
- **RF-18 — Contrato normativo por tipo.** Cada tipo/familia habilitado debe tener ficha coherente de identidad, representación, operaciones, combinaciones, ownership, errores, límites y matriz de certificación. Una decisión/API pendiente bloquea habilitar la capacidad afectada; no se completan huecos por analogía. **Origen:** `docs/contratos_tipos.md`, §§11–13; `docs/INVENTARIO_TIPOS.md`, §§17–18.

## 4. Reglas de negocio y casos límite

1. Cada valor no-Copy tiene un dueño único; mover transfiere el dueño y deja el origen inaccesible hasta reinicialización válida. `.clone()` es explícito. La inferencia no inserta boxing, sharing, locks ni asignaciones observables. **Fuente:** `ESPECIFICACION_V0.md`, §4; `tipos.md`.
2. El estado se sigue por proyección: mover un campo no mueve sus hermanos; leer el agregado completo se rechaza mientras haya componentes movidos/no inicializados. Las uniones de ramas y bucles son conservadoras. **Fuente:** `ESPECIFICACION_V0.md`, §4.4; `CERTIFICACION_INTEGRAL_SEGURIDAD.md`, §2.
3. read permite préstamo compartido, mut requiere exclusividad y own transfiere propiedad. Llamadas sin firma/contrato verificable se rechazan. `from` debe demostrar que el retorno deriva del origen declarado en todos los caminos. **Fuente:** `ESPECIFICACION_V0.md`, §§4.2–4.5; `CERTIFICACION_INTEGRAL_SEGURIDAD.md`, §§1 y 4.
4. Los literales de texto son la forma directa de escribir texto; al materializarse como String son propietarios. String y str no son intercambiables; no se presume una API constructora no definida. **Fuente:** `ESPECIFICACION_V0.md`, §3.1; `tipos.md`.
5. Índices, rangos, tamaños, capacidades, offsets, multiplicaciones de bytes y alineamiento deben validarse antes del acceso/cálculo. Overflow y conversiones tienen semántica explícita e igual en ambos backends. **Fuente:** `tipos.md`, fases 2, 3 y 6 y catálogo numérico; `CERTIFICACION_INTEGRAL_SEGURIDAD.md`; `BACKENDS_C_ASM.md`.
6. Una asignación fallida o inicialización parcial conserva un estado de propiedad coherente; solo se destruyen componentes realmente inicializados y no movidos. Cada propietario vivo al salir se transfiere, retorna o destruye. **Fuente:** `CERTIFICACION_INTEGRAL_SEGURIDAD.md`, §5; `IR_VEGA_V0.md`.
7. En FFI, una declaración/const/contrato no prueba el comportamiento del binario externo. Sin representación, lifetime, aliasing, allocator, destructor y efectos demostrables, se rechaza; FFI in-process no es sandbox. **Fuente:** `REGLAS_FFI_C.md`; `FFI_ABI.md`; `ESPECIFICACION_V0.md`, §4.7.
8. Future/async solo se certifican cuando su state machine, polling, cancelación y destrucción estén definidos e implementados. Los tipos previstos en catálogos ampliados no se habilitan solo por documentación. **Fuente:** `tipos.md`; `coleciones_estructuras.md`; `ESPECIFICACION_V0.md`, §§3 y 9.
9. Un resultado aislado de sanitizer o una prueba C independiente no certifica seguridad de Vega; pruebas de ejecución, oráculos y gate CI deben corresponder al pipeline y a las capacidades declaradas. **Fuente:** `CERTIFICACION_INTEGRAL_SEGURIDAD.md`; `tests/seguridad/README.md`.

## 5. Requisitos no funcionales

Los umbrales siguientes son **propuestas**; no se consideran decisiones aprobadas hasta que el usuario las confirme. Las propuestas se formulan sobre el corpus y targets declarados, no como prueba matemática de seguridad universal.

| ID | Requisito medible propuesto | Métrica/umbral propuesto | Fuente | Aprobación |
|---|---|---|---|---|
| RNF-01 | Rechazo conservador en el corpus de seguridad | 100% de fixtures negativos conocidos rechazan antes de emitir C/ASM; 0 negativos emitidos como código | `ESPECIFICACION_V0.md` §§4, 10; `CERTIFICACION_INTEGRAL_SEGURIDAD.md` §§1–8 | Pendiente |
| RNF-02 | Equivalencia del subconjunto común | 100% de fixtures diferenciales declarados producen igual stdout, stderr controlado, exit code y efectos instrumentados en C/ASM | `tipos.md` fases 1/9; `BACKENDS_C_ASM.md`; `CERTIFICACION_INTEGRAL_SEGURIDAD.md` §8 | Pendiente |
| RNF-03 | Destrucción y sanitizers | 0 OwnerId/AllocationId con destrucción duplicada o perdida en el corpus; 0 hallazgos ASan/UBSan en caminos ejecutados | `CERTIFICACION_INTEGRAL_SEGURIDAD.md` §5; `tipos.md` aceptación por fase | Pendiente |
| RNF-04 | Límites de target y backend | 100% de la matriz de target/backend declarada pasa sus positivos; 100% de capacidades fuera de matriz se rechazan antes de emitir artefacto | `BACKENDS_C_ASM.md`; `FFI_ABI.md`; `tipos.md` | Pendiente |
| RNF-05 | Reproducibilidad de pruebas generativas | 100% de casos generativos registran seed, configuración y resultado; una semilla guardada reproduce la misma entrada y clasificación | `CERTIFICACION_INTEGRAL_SEGURIDAD.md` §6; `tests/seguridad/README.md` | Pendiente |
| RNF-06 | Rendimiento fuera de FFI | Propuesta: overhead mediano ≤2% en tiempo de ejecución y ≤2% en compilación frente a baseline de la misma revisión para programas sin FFI, medido con benchmark fijado y 30 ejecuciones | `REGLAS_FFI_C.md` §5; AGENTS “Obligaciones para todo cambio FFI” | Pendiente; umbral inferido |

## 6. Fuera de alcance

- C++ y self-hosting durante esta etapa; requieren petición/decisión explícita. **Fuente:** `AGENTS.md`; `ARQUITECTURA_COMPILADOR.md`, §7.
- `unsafe` en código fuente Vega v0, anotaciones de confianza (`trusted`, `extern_verified`) o supuestos de que bibliotecas externas son seguras por declaración. **Fuente:** `ESPECIFICACION_V0.md`, §§9 y “Política de operaciones inseguras”; `REGLAS_FFI_C.md`.
- Fallback oculto C↔ASM, traducción ASM mediante C, reconstrucción de semántica desde AST en backends de producción o representación genérica de tipos desconocidos. **Fuente:** `BACKENDS_C_ASM.md`; `ARQUITECTURA_COMPILADOR.md`.
- Habilitar como soporte v0 los tipos de catálogo ampliado (por ejemplo BigInt, Decimal, racionales, complejos, tipos de bits, tensores, fórmulas/unidades) sin decisión normativa, implementación y certificación específicas. **Fuente:** `tipos.md`; `coleciones_estructuras.md`; `formulas_nativas.md`; `ESPECIFICACION_V0.md`.
- Afirmar equivalencia completa con Rust o seguridad absoluta de bibliotecas/artefactos externos arbitrarios. **Fuente:** `tipos.md`; `ESPECIFICACION_V0.md`; `REGLAS_FFI_C.md`.

## 7. Fuentes de decisión y trazabilidad

No se encontró un directorio/archivo ADR independiente. Las decisiones aprobadas y normativas están en `docs/ESPECIFICACION_V0.md`, `docs/ARQUITECTURA_COMPILADOR.md`, `docs/REGLAS_FFI_C.md`, `docs/contratos_tipos.md` y las especificaciones IR/ABI. El backlog debe enlazar estos documentos como fuentes de decisión y no inventar IDs ADR.

La fuente del alcance y del orden es `docs/tipos.md`; las definiciones por tipo, restricciones y composición son `docs/contratos_tipos.md`; decisiones normativas transversales se trazan en `docs/ESPECIFICACION_V0.md`, `docs/ARQUITECTURA_COMPILADOR.md`, `docs/REGLAS_FFI_C.md`, `docs/IR_VEGA_V0.md`, `docs/FFI_ABI.md` y `docs/FFI_C_ABI.md`. La matriz de estado se mantiene fuera de este PRD en `ESTADO-AVANCE.md`.

## 8. Dependencias entre fases y posibles inversiones

El roadmap documenta el orden; las dependencias técnicas que no están expresadas literalmente están marcadas **INFERRED** y quedan como preguntas abiertas. No se debe convertir ninguna en una reordenación aprobada sin resolver la pregunta correspondiente.

| Fase | Necesita | Dependencia posterior o inversión detectada | Base documental |
|---|---|---|---|
| 1 / 1.1 — String y propietarios | Verified IR/Resource SSA, OwnerId y transiciones de propiedad/Drop del modelo | Fase 1.1 cierra según sus propios puntos y evidencia; sus exclusiones explícitas no bloquean ese cierre. “Fase 1.6” es una subfase del roadmap Resource SSA (el mismo documento de Fase 1.1 enumera las subfases 1.2–1.7); no es la Fase 6 del roadmap de tipos. Ambas etapas tratan identidad dinámica de colecciones, pero pertenecen a secuencias distintas. | `FASE_1_1_MODELO_COMPLETO_PROPIETARIOS.md` §§1, 6, 8–9; `RESOURCE_SSA_OWNER_MODEL.md` §§75–113; `tipos.md`, Fase 6 |
| 2 — Escalares | Tipos físicos, operaciones y semántica numérica verificada | **INFERRED:** agregados (Fase 3) deben poder almacenar escalares y consumir sus layouts; el trabajo escalar puede cerrarse antes si se limita a valores independientes. | `tipos.md` fases 2–3; `contratos_tipos.md` §2 |
| 3 — Agregados | Escalares, layouts, proyecciones, movimiento parcial y Drop | **INFERRED:** genéricos de Fase 4 son necesarios para certificar agregados paramétricos, pero no para agregados monomórficos. La fase puede requerir criterio de salida por subalcance y revalidación posterior. | `tipos.md` fases 3–4; `contratos_tipos.md` §5 |
| 4 — Genéricos/traits | Tipos concretos y layouts; genéricos requieren agregados con layout | El orden ya coloca agregados antes de genéricos. **INFERRED:** las pruebas de agregados genéricos se deben diferir hasta Fase 4, no usarlas para bloquear el cierre monomórfico de Fase 3. | `tipos.md` fase 4 (“Dependencia de las fases posteriores”); `contratos_tipos.md` §§1, 9 |
| 5 — Option/Result | Variantes/payloads de Enum (Fase 3), especialización (Fase 4), movimientos y Drop | **INFERRED:** Option en Fase 8 (Weak upgrade) y Result en llamadas/colecciones quizá deban consumirse tras fase 5; el roadmap no aclara si las combinaciones con esos recursos bloquean cierres anteriores. | `tipos.md` fases 5 y 8; `contratos_tipos.md` §§4, 7 |
| 6 — Colecciones | Genéricos (Fase 4), allocator/identidad dinámica, Drop por elemento; Option/Result para APIs de extracción/errores | **INFERRED:** las colecciones requieren Option/Result (Fase 5) para `get`/`pop`/errores, así que el orden está satisfecho para esas APIs. La instrumentación de OwnerId/AllocationId de la Fase 1.1 no basta por sí sola para IDs de elementos. | `tipos.md` fases 1, 5–6; `RESOURCE_SSA_OWNER_MODEL.md` §§75–113; `contratos_tipos.md` §6 |
| 7 — Vistas/préstamos | String/str (Fase 1), Slice/Array (Fase 3), genéricos (Fase 4), CFG/liveness | **INFERRED:** la Fase 7 debería depender de cierres parciales/revisitables de 1, 3 y 4; el orden lineal ya los precede, pero no declara gates de reapertura. | `tipos.md` fases 1, 3–4, 7; `OWNERSHIP_CFG_V0.md`; `contratos_tipos.md` §5.4 |
| 8 — Box/Shared/Weak/Mutex | Genéricos, Drop, exclusividad, Option para Weak upgrade y préstamos/lifetimes | **INFERRED:** necesita Option (fase 5), vistas/loans (fase 7) y recursos compuestos (fase 3); esos preceden fase 8 en la secuencia, pero cierre parcial no garantiza esas composiciones. | `tipos.md` fases 3–5, 7–8; `contratos_tipos.md` §7 |
| 9 — Integración/certificación | Todos los anteriores, toolchains, oráculos, sanitizer y suites diferenciales | **INFERRED:** `Future[Result[String, Error]]` aparece como combinación de fase 9 aunque Future/state machine/cancelación no tenga fase de implementación completa en la secuencia 1–9. Debe definirse si es requisito de v0 o catálogo futuro. | `tipos.md` fase 9 y §§3/Estado; `contratos_tipos.md` §§7.4 y 11; `CERTIFICACION_INTEGRAL_SEGURIDAD.md` |

## 9. INFERRED y decisiones pendientes — preguntas por resolver

Se preguntarán de una en una y en orden de bloqueo. Estas son las preguntas detectadas; no se toma ninguna respuesta por inferencia:

1. **Resuelta por la instrucción del usuario — Criterio de cierre de Fase 1.1:** se exige todo lo que la fase incluye en §§1, 6 y 8–9, con evidencia ejecutada; lo que la fase excluye no bloquea el cierre. Se aplica junto con la distinción documental entre Drop del modelo de OwnerId y Drop físico del runtime.
2. **Q-02 — Fase 2:** ¿El cierre de escalares se limita a valores escalares independientes, permitiendo posponer su almacenamiento/Drop en agregados hasta Fase 3, o requiere ya integración en agregados? Fuentes: `tipos.md`, fases 2–3; `contratos_tipos.md` §2.
3. **Q-03 — Fase 3:** ¿Fase 3 se cierra para agregados monomórficos y se reabre/expande tras Fase 4 para agregados genéricos? Fuentes: `tipos.md`, fases 3–4; `contratos_tipos.md` §§5, 9.
4. **Q-04 — Fase 4:** ¿Aceptas que los casos de prueba de agregados genéricos se difieran a Fase 4, sin bloquear el cierre monomórfico de Fase 3? Fuentes: `tipos.md`, fase 4; `contratos_tipos.md` §§5, 9.
5. **Q-05 — Fase 5/8:** ¿Las composiciones Option/Result con Shared/Weak y sus operaciones de upgrade/error se consideran requisito de cierre de Fase 5, Fase 8 o solo de Fase 9? Fuentes: `tipos.md`, fases 5, 8–9; `contratos_tipos.md` §§4, 7.
6. **Q-06 — Fase 6:** ¿Las APIs de colecciones que retornan Option/Result deben bloquear el cierre de Fase 6 hasta tener Fase 5 general, o se permite certificar especializaciones concretas con los contratos explícitos disponibles? Fuentes: `tipos.md`, fases 5–6; `contratos_tipos.md` §6.
7. **Q-07 — Fase 7:** ¿Fase 7 puede cerrar sobre los subconjuntos concretos de origen (String/str y Slice de Array/lista soportados), con matriz de soporte por combinación, o exige todos los tipos/colecciones del roadmap? Fuentes: `tipos.md`, fases 3–4 y 7; `contratos_tipos.md` §5.4.
8. **Q-08 — Fase 8:** ¿Fase 8 exige todas las composiciones de Box/Shared/Weak/Mutex con Option/Result, agregados y colecciones, o se permite cierre por combinaciones enumeradas y certificadas? Fuentes: `tipos.md`, fases 3–8; `contratos_tipos.md` §7.
9. **Q-09 — Fase 9/Future:** ¿`Future[Result[String, Error]]` debe quedar como requisito de v0 pese a que el roadmap no define una fase previa para state machine, polling, cancelación y Drop de async, o debe retirarse del criterio de Fase 9 hasta aprobar una fase de async? Fuentes: `tipos.md`, fases 8–9 y sección Future; `contratos_tipos.md` §7.4.
10. **Q-10 — usuarios:** ¿Confirmas los cuatro grupos de usuarios marcados INFERRED en §2, o quieres quitar/cambiar alguno? Fuentes contextuales: `ESPECIFICACION_V0.md`; `ARQUITECTURA_COMPILADOR.md`; `CERTIFICACION_INTEGRAL_SEGURIDAD.md`.
11. **Q-11 — métricas RNF:** ¿Apruebas los umbrales propuestos para RNF-01…RNF-05 tal como están en §5? (RNF-06 se pregunta por separado porque el 2% y las 30 ejecuciones son una propuesta inferida sin baseline de benchmark aprobado.) Fuentes: documentos citados en la tabla RNF.
12. **Q-12 — rendimiento RNF-06:** ¿Apruebas el umbral propuesto de overhead mediano ≤2% en tiempo de ejecución y compilación, medido con 30 ejecuciones frente a baseline fijado, para programas sin FFI? Fuente: `REGLAS_FFI_C.md` §5; el umbral y protocolo numéricos son INFERRED.

El criterio de cierre de Fase 1.1 quedó resuelto por la instrucción del usuario y las fuentes citadas. La relación entre Fase 1.6 de Resource SSA y Fase 6 del roadmap de tipos quedó resuelta al comprobar que pertenecen a secuencias distintas, aunque se relacionen en su alcance. La siguiente pregunta pendiente es Q-02 (Fase 2). Después se continuará una pregunta por turno. Los RNF conservan estado “pendiente de aprobación” hasta recibir una respuesta afirmativa o ajuste.

**Estado:** este PRD continúa en revisión. Su aprobación, los umbrales RNF y las preguntas pendientes de §9 siguen sin resolverse; este documento no crea por sí solo un backlog de implementación.
