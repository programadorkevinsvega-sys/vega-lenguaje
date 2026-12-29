# MISIÓN ARQUITECTÓNICA — VEGA AI ECOSYSTEM, PARALLEL COMPUTING & VERIFIED BOOTSTRAP

> **Archivo de la misión original.** Este documento conserva la solicitud y los criterios iniciales. Las especificaciones canónicas y el estado actual se mantienen en los documentos enlazados desde `AGENTS.md` y en el roadmap correspondiente. Si este texto histórico difiere de una especificación canónica posterior, prevalece la especificación canónica; no se debe tratar este archivo como estado de implementación.


# TERCERA AMPLIACIÓN: HERRAMIENTAS PARA AGENTES IA, ACELERACIÓN POR HARDWARE Y CADENA DE CONFIANZA FORMAL

## 1. VISIÓN GENERAL

Quiero ampliar la arquitectura de Vega con tres capacidades fundamentales:

**A. Vega AI Integration & Tooling**

Integración oficial con editores, herramientas de desarrollo y agentes de inteligencia artificial mediante LSP, MCP y APIs locales independientes de cualquier proveedor.

**B. Vega Parallel & Hardware Computing**

Computación paralela, optimizaciones SIMD, CPU multinúcleo, GPU y aceleradores especializados, manteniendo una sola semántica y garantías verificables.

**C. Vega Verified Bootstrap & Trust Chain**

Construir una cadena de confianza verificable para el compilador, el núcleo de demostración matemática y las propias herramientas que verifican las pruebas.

No quiero que estas capacidades sean proyectos independientes ni soluciones improvisadas.

Deben formar parte de la arquitectura oficial de Vega y conectarse con:

- Verified IR.
- Resource SSA.
- Vega Formal Verification.
- Vega Developer & Agent Experience.
- Los tres backends previstos.
- El sistema de tipos.
- Ownership y seguridad de memoria.
- El futuro self-hosting.

**Objetivo final: que Vega pueda trabajar directamente con agentes de IA, aprovechar el hardware moderno y construir una cadena progresivamente demostrable de confianza desde sus herramientas hasta sus ejecutables.**

---

## 2. REPOSITORIO Y CONTEXTO

**Repositorio:**

https://github.com/programadorkevinsvega-sys/vega-lenguaje

**Rama de trabajo existente:**

`feature/phase-1-1-owner-model-completion`

**PR existente:** #11.

Antes de modificar documentación, inspecciona:

1. La rama y el commit remoto actuales.
2. El estado real de P0.
3. Los documentos creados por las dos misiones anteriores.
4. La arquitectura del compilador.
5. La especificación normativa.
6. La documentación de tipos, backends y Verified IR.
7. El roadmap de Vega Formal Verification.
8. El roadmap de Vega DX/AX.

Las dos misiones anteriores ya incorporaron:

- Vega Formal Verification.
- Vega Developer & Agent Experience.

No vuelvas a crear documentos duplicados ni a definir contratos diferentes para las mismas capacidades.

Integra esta misión con esos documentos y utiliza referencias cruzadas.

Si los nombres documentales existentes son diferentes a los previstos en este prompt, conserva los nombres canónicos existentes.

## 3. INVARIANTES ARQUITECTÓNICOS OBLIGATORIOS

Esta ampliación no sustituye absolutamente nada de lo aprobado.

Se conserva:

- Un solo lenguaje.
- Una sola semántica.
- Un solo frontend.
- Sistema de tipos de Vega.
- Ownership, movimientos, préstamos y lifetimes.
- `String`, `str`, colecciones y estructuras.
- `Option`, `Result`, `From` y `?`.
- Drop determinista.
- Verified IR.
- Resource SSA.
- CFG.
- `ValueId`, `OwnerId`, `AllocationId` y `LoanId`.
- Backends C y ASM.
- Futuro backend nativo propio.
- Self-hosting.
- Vega Formal Verification.
- Vega DX/AX.
- Vega Web.
- Vega Data.
- Vega RPC.
- Tipos científicos, matemáticos y de IA.
- La futura infraestructura oficial de Vega.

Ninguna de las nuevas capacidades puede introducir:

- Un frontend paralelo.
- Una segunda semántica.
- Un sistema de ownership alternativo.
- Una IR de optimización desconectada de Verified IR.
- Un verificador de propiedades que sustituya al núcleo formal.
- Una interfaz dependiente exclusivamente de Codex, Claude u otro proveedor.
- Una GPU o acelerador que cambie silenciosamente el resultado semántico de un programa.

Todas las funcionalidades deben respetar las reglas normativas del lenguaje.

---

# PARTE I — VEGA AI INTEGRATION & TOOLING

## 4. OBJETIVO: INTEGRACIÓN OFICIAL CON AGENTES DE IA

Vega debe poder utilizarse directamente desde agentes de inteligencia artificial, editores y sistemas automatizados.

Quiero que Codex, Claude y cualquier agente compatible puedan trabajar con Vega sin depender de prompts improvisados ni de documentación externa para descubrir las reglas del lenguaje.

La integración debe permitir que un agente:

1. Conozca la versión y configuración real del compilador.
2. Consulte los tipos y operaciones disponibles.
3. Consulte las firmas reales de funciones y métodos.
4. Consulte los contratos y restricciones de cada API.
5. Conozca los backends y targets soportados.
6. Lea documentación oficial contextual.
7. Analice errores estructurados.
8. Ejecute comprobaciones del compilador.
9. Genere y modifique código con información suficiente.
10. Solicite correcciones justificadas.
11. Ejecute pruebas y obtenga sus resultados.
12. Consulte obligaciones de demostración matemática.
13. Construya posibles demostraciones.
14. Envíe certificados al núcleo formal para su comprobación.

El agente puede proponer una implementación o una prueba.

**Nunca puede declarar por sí mismo que una implementación o demostración es correcta.**

La aceptación corresponde al compilador, sus verificadores y el núcleo formal.

## 5. LSP OFICIAL DE VEGA

Diseña un Language Server Protocol oficial.

LSP debe ser un adaptador sobre los servicios canónicos del compilador.

No debe mantener una implementación diferente de análisis semántico ni inventar información que el compilador no tenga.

### Funcionalidades mínimas

- Diagnósticos en tiempo real.
- Autocompletado contextual.
- Hover con documentación y contratos.
- Ir a definición.
- Buscar referencias.
- Renombrado seguro.
- Información de tipos inferidos.
- Ayuda de firmas.
- Navegación de módulos y dependencias.
- Visualización de errores de ownership.
- Visualización de préstamos y duración.
- Información de capacidades por backend.
- Integración con `vega explain`.
- Integración con el sistema de documentación.
- Formato de código.
- Acciones de corrección cuando sean seguras.

### Capacidades avanzadas

Preparar una arquitectura para:

- Visualizar CFG.
- Consultar Verified IR.
- Inspeccionar operaciones Resource SSA.
- Mostrar relaciones de propiedad y préstamos.
- Visualizar rutas de destrucción.
- Identificar las limitaciones de un backend.
- Consultar obligaciones y certificados formales.
- Mostrar qué partes del programa están formalmente demostradas.

Estas funciones deben consultar las representaciones reales del compilador.

No reconstruyas ownership desde un análisis del editor que pueda contradecir al compilador.

### Integraciones

El servidor debe poder utilizarse desde:

- Visual Studio Code.
- Zed.
- Neovim.
- Emacs.
- Otros editores compatibles con LSP.

No hagas que Vega dependa de un único editor.

---

## 6. SERVIDOR MCP OFICIAL DE VEGA

Quiero un servidor MCP oficial que permita a agentes externos interactuar con el ecosistema.

Su nombre conceptual será:

**Vega MCP Server**

MCP será un adaptador de acceso a las capacidades del compilador y de las herramientas oficiales, no una dependencia interna del lenguaje.

El CLI y las APIs locales deben seguir funcionando sin MCP.

### Herramientas que debe poder exponer

Diseña interfaces estructuradas para operaciones como:

**Información del proyecto**

```text
vega.project.inspect
vega.project.structure
vega.project.dependencies
vega.project.configuration
```

**Lenguaje y tipos**

```text
vega.language.capabilities
vega.language.types
vega.language.symbols
vega.language.signatures
vega.language.contracts
vega.language.constraints
```

**Documentación**

```text
vega.docs.search
vega.docs.read
vega.docs.explain
vega.diagnostics.explain
```

**Compilación y pruebas**

```text
vega.compiler.check
vega.compiler.build
vega.compiler.capabilities
vega.tests.run
vega.tests.results
```

**Corrección**

```text
vega.diagnostics.analyze
vega.diagnostics.suggest_fixes
vega.code.analyze
vega.code.validate
```

**Verificación formal**

```text
vega.proofs.obligations
vega.proofs.propose
vega.proofs.check
vega.proofs.certificates
vega.formal.status
```

Los nombres son identificadores conceptuales. Define el contrato y la nomenclatura definitiva antes de implementarlos.

No presentes como disponibles las operaciones que todavía no existan.

### Requisitos de seguridad del servidor

El servidor debe:

- Restringir las operaciones al workspace autorizado.
- Validar parámetros.
- Evitar ejecución arbitraria por instrucciones recibidas del agente.
- Separar consultas de solo lectura de acciones que modifican archivos.
- Exigir autorización para operaciones destructivas.
- No modificar configuraciones sensibles sin aprobación.
- No ejecutar binarios externos no autorizados.
- Registrar acciones relevantes.
- Proporcionar resultados estructurados.
- Manejar timeouts y cancelación.
- No exponer secretos ni variables sensibles.
- Ser independiente del proveedor del modelo.

Una llamada MCP no debe poder eludir las verificaciones normales del compilador.

### Integración entre LSP, MCP y DX/AX

Las tres interfaces deben utilizar una fuente canónica:

```text
                 Vega Compiler Core
                         |
             Canonical Language Services
                         |
          +--------------+--------------+
          |              |              |
          v              v              v
         CLI             LSP            MCP
          |              |              |
       Humanos        Editores       Agentes IA
```

No mantener catálogos duplicados de tipos, diagnósticos y capacidades.

LSP y MCP deben compartir la información canónica de Vega.

---

## 7. IA COMO ASISTENTE DE IMPLEMENTACIÓN Y DEMOSTRACIÓN

La integración deberá permitir que agentes de IA ayuden a:

- Crear proyectos.
- Construir APIs.
- Desarrollar backends.
- Organizar módulos.
- Implementar bibliotecas.
- Corregir diagnósticos.
- Analizar ownership.
- Identificar contratos incumplidos.
- Preparar pruebas.
- Proponer invariantes.
- Crear lemas.
- Generar posibles demostraciones.
- Producir certificados para el núcleo formal.

El ciclo de trabajo deseado:

```text
Tarea del usuario
       |
       v
Agente consulta Vega
       |
       v
Consulta documentación y capacidades reales
       |
       v
Genera implementación
       |
       v
Compilador analiza y verifica
       |
       v
Diagnósticos explican errores
       |
       v
Agente propone correcciones
       |
       v
Pruebas y contratos
       |
       v
Agente propone demostraciones
       |
       v
Núcleo formal verifica los certificados
       |
       v
Resultado comprobable
```

El agente puede explorar varias soluciones, pero ninguna debe aceptarse por ser una respuesta plausible de IA.

---

# PARTE II — VEGA PARALLEL & HARDWARE COMPUTING

## 8. OBJETIVO: PROGRAMACIÓN PARALELA Y ACELERACIÓN POR HARDWARE

Quiero que Vega pueda aprovechar las capacidades del hardware moderno sin sacrificar la semántica común, la seguridad de memoria ni la posibilidad de verificación formal.

No quiero limitar Vega a generar código secuencial.

El lenguaje debe poder evolucionar hacia:

- Vectorización SIMD.
- CPU multinúcleo.
- Ejecución paralela.
- GPU.
- Aceleradores especializados.
- Computación científica de alto rendimiento.
- Operaciones optimizadas para matrices y tensores.
- Procesamiento masivo de datos.
- Inferencia y entrenamiento de modelos de IA.

Estas capacidades deben diseñarse como una ampliación coherente de Verified IR y Resource SSA.

No introducir un backend paralelo que tome decisiones semánticas independientes.

## 9. MODELO FORMAL DE CONCURRENCIA Y PARALELISMO

Antes de implementar instrucciones, define la semántica.

Debe establecer cómo se relacionan:

- Ownership.
- `Send`.
- `Shared[T]`.
- `Weak[T]`.
- `Mutex[T]`.
- Préstamos.
- Lifetimes.
- Aliasing.
- Acceso concurrente.
- Transferencia de recursos.
- Sincronización.
- Cancelación.
- Errores.
- Terminación.

### Propiedades obligatorias

La arquitectura debe poder comprobar y demostrar progresivamente:

1. Ausencia de data races.
2. Ausencia de aliasing mutable incompatible.
3. Transferencias válidas entre hilos.
4. Exclusividad de accesos mutables.
5. Accesos correctamente sincronizados.
6. Destrucción determinista de recursos.
7. Ausencia de uso después de liberar memoria.
8. Ausencia de doble liberación.
9. Correcta finalización y cancelación de tareas.
10. Validez de las condiciones de sincronización.

La concurrencia no debe habilitarse solamente porque el runtime disponga de hilos.

Debe existir un modelo formal que determine qué operaciones son válidas.

## 10. SIMD Y VECTORIZACIÓN

Vega deberá disponer de una arquitectura de optimización vectorial.

Diseña cómo representar operaciones vectorizables en la IR común.

Objetivos:

- Operaciones sobre múltiples valores.
- Vectorización de bucles.
- Cálculo numérico.
- Procesamiento de imágenes.
- Operaciones matriciales.
- Operaciones tensoriales.
- Reducción y acumulación.
- Detección de capacidades de CPU.
- Selección de variantes compatibles con el target.

Debe contemplarse la compatibilidad con instrucciones SIMD del hardware, por ejemplo familias SSE, AVX y futuras extensiones aplicables.

No hardcodear una arquitectura concreta en la semántica del lenguaje.

### Reglas numéricas

La vectorización debe respetar los contratos numéricos de Vega.

Prestar especial atención a:

- IEEE-754.
- Overflow.
- Redondeo.
- NaN.
- Infinito.
- Valores subnormales.
- Operaciones de reducción.
- Orden de evaluación.
- Resultados reproducibles.

No habilitar `fast-math` silenciosamente.

Si una optimización modifica la semántica numérica observable, debe requerir una política o modo explícito aprobado y documentado.

## 11. CPU MULTINÚCLEO Y EJECUCIÓN PARALELA

Diseña el runtime y la representación intermedia para poder ejecutar trabajo paralelo.

Contemplar:

- Threads.
- Tasks.
- Pools de ejecución.
- Work stealing, si resulta apropiado.
- Sincronización.
- Mutex.
- Canales o mecanismos de comunicación tipados.
- Operaciones de reducción.
- Cancelación.
- Propagación de errores.
- Gestión de recursos.
- Planificación.

La API y sintaxis definitivas deben diseñarse antes de habilitar construcciones fuente.

No importar simplemente la semántica de otros lenguajes.

Todas las tareas deben cumplir el modelo de ownership y seguridad de Vega.

## 12. GPU Y ACELERADORES ESPECIALIZADOS

Vega debe poder evolucionar hacia ejecución en GPU y otros aceleradores.

Investiga opciones tecnológicas y define una arquitectura extensible.

Considera, según los targets y necesidades reales:

- GPU NVIDIA.
- GPU AMD.
- GPU Intel.
- APIs de computación multiplataforma.
- Aceleradores especializados.
- Futuros dispositivos de cómputo.

No comprometer el diseño a un único fabricante ni a una tecnología propietaria.

### Requisitos del modelo GPU

Definir formalmente:

- Memorias y espacios de memoria.
- Transferencias CPU/GPU.
- Propiedad de buffers.
- Vistas y préstamos.
- Lifetime de datos.
- Sincronización.
- Ejecución de kernels.
- Shape y layout.
- Strides.
- Límites.
- Errores de dispositivo.
- Fallos de asignación.
- Cancelación cuando sea posible.
- Destrucción de recursos.

El sistema de tipos y la IR deben poder representar estas diferencias.

No permitir que un buffer GPU se utilice como un objeto CPU ordinario sin una operación y contrato que lo autoricen.

## 13. TENSORES, MATRICES Y COMPUTACIÓN CIENTÍFICA

Esta arquitectura debe integrarse con el roadmap de tipos ya aprobado.

Especialmente:

- `Float16`.
- `BFloat16`.
- `Float32`.
- `Float64`.
- `Complex`.
- `Rational`.
- `Decimal`.
- `Matrix[T]`.
- `Tensor[T,N]`.
- `NDArray[T,N]`.
- `SparseMatrix[T]`.
- `SparseTensor[T,N]`.
- `Quantity[T,Dimension]`.
- `VectorN[T]`.
- Autodiferenciación.

Diseña cómo las operaciones tensoriales pueden:

- Comprobar dimensiones.
- Validar shapes.
- Mantener layouts.
- Gestionar memoria.
- Aprovechar CPU y GPU.
- Ejecutar operaciones optimizadas.
- Participar en demostraciones matemáticas cuando corresponda.

No declarar tensores ni GPU implementados por aparecer en los documentos.

El soporte debe integrarse en todos los niveles necesarios.

## 14. OPTIMIZACIONES CON PRESERVACIÓN FORMAL

Cada optimización deberá tener una justificación verificable.

El futuro sistema de Vega Formal Verification debe poder comprobar que las transformaciones de optimización preservan la semántica.

Establece un camino para demostrar:

- Eliminación de código muerto.
- Propagación de constantes.
- Inlining.
- Simplificación algebraica válida.
- Vectorización.
- Reordenamiento de operaciones.
- Paralelización.
- Transformaciones de loops.
- Especialización de genéricos.
- Optimización de memoria.
- Transferencia y planificación de operaciones GPU.

No basta con que la optimización sea habitual o que produzca buenos benchmarks.

Cada transformación debe tener:

- Precondiciones.
- Postcondiciones.
- Invariantes.
- Justificación matemática.
- Pruebas negativas.
- Relación formal con la IR original.
- Evidencia de preservación semántica.

Si una transformación no puede demostrarse dentro del nivel de garantía ofrecido, deberá conservar una clasificación de confianza distinta y no presentarse como formalmente verificada.

---

# PARTE III — VEGA VERIFIED BOOTSTRAP & TRUST CHAIN

## 15. OBJETIVO: VERIFICAR TAMBIÉN LAS HERRAMIENTAS DE VERIFICACIÓN

Esta es una de las metas más ambiciosas del proyecto.

No quiero que Vega dependa indefinidamente de un núcleo formal cuya corrección simplemente damos por supuesta.

Quiero desarrollar una cadena de confianza en la que podamos demostrar progresivamente la integridad y corrección de las herramientas que intervienen en la verificación.

Incluye:

- Núcleo de demostración matemática.
- Comprobador de certificados.
- Generador de obligaciones de prueba.
- Herramientas de demostración.
- Compilador.
- Herramientas de construcción.
- Artefactos generados.
- Biblioteca formal.
- Runtime y dependencias relevantes.
- Bootstrap del propio ecosistema.

El objetivo no es afirmar que ningún componente externo necesita confianza.

El objetivo es reducir explícitamente la base de confianza, demostrar la mayor cantidad posible de componentes y documentar las hipótesis restantes.

## 16. CADENA DE CONFIANZA EXPLÍCITA

Diseña una arquitectura que permita identificar:

1. Qué componentes se consideran raíz de confianza.
2. Qué componentes tienen demostraciones formales.
3. Qué componentes verifican certificados.
4. Qué componentes tienen construcción reproducible.
5. Qué componentes son comprobados por herramientas independientes.
6. Qué dependencias externas permanecen confiadas.
7. Qué parte de la cadena sigue pendiente.

No permitas que una compilación exitosa se interprete como demostración de corrección.

La reproducibilidad es una propiedad importante, pero no sustituye a la demostración formal.

## 17. BOOTSTRAP POR ETAPAS

Diseña una estrategia realista para el arranque y reconstrucción de las herramientas.

Como mínimo, estudia esta organización conceptual:

### Etapa 0 — Raíz de confianza

Un núcleo inicial pequeño, identificado y auditable.

Debe tener reglas formales bien definidas y una política estricta para aceptar certificados.

### Etapa 1 — Construcción inicial

La herramienta inicial construye el compilador, las herramientas formales y las bibliotecas necesarias.

Los artefactos deben estar vinculados a versiones y hashes exactos de sus fuentes y dependencias.

### Etapa 2 — Verificación independiente

Las demostraciones y los certificados del sistema se comprueban utilizando el núcleo formal establecido.

Cuando resulte posible, las herramientas críticas deben verificarse también con un comprobador independiente.

### Etapa 3 — Reconstrucción

Las herramientas reconstruyen sus propias versiones.

Se comparan los resultados generados con reglas reproducibles y diferencias justificadas.

### Etapa 4 — Bootstrap formal

Se demuestra progresivamente que las transformaciones de las herramientas y su reconstrucción conservan las propiedades establecidas.

### Etapa 5 — Self-hosting verificable

El compilador y las herramientas formales podrán evolucionar hacia implementaciones escritas en Vega, reconstruidas y verificadas mediante una cadena explícita.

No declares una cadena circularmente confiable.

Debe existir una raíz de confianza claramente identificada y una estrategia matemática para reducir las hipótesis.

## 18. PROPIEDADES DE LOS ARTEFACTOS

Diseña un modelo de integridad y reproducibilidad para:

- Fuentes.
- Dependencias.
- Toolchains.
- Certificados.
- Bibliotecas.
- Compiladores.
- Núcleo formal.
- Runtime.
- Ejecutables.
- Manifiestos de construcción.

Contemplar:

- Hashes criptográficos.
- Versiones de semántica.
- Identidad de compilador.
- Identidad de target.
- Configuración de compilación.
- Dependencias transitivas.
- Certificados asociados.
- Resultado de verificaciones.
- Procedencia de artefactos.
- Reconstrucción reproducible.

Los hashes demuestran identidad de datos, no corrección matemática por sí solos. No confundir integridad criptográfica con prueba de semántica.

## 19. SELF-HOSTING Y VERIFICACIÓN FORMAL

Esta misión debe integrarse con las decisiones ya aprobadas sobre self-hosting.

La meta futura es que Vega pueda:

1. Compilar su propio compilador.
2. Reconstruir sus herramientas.
3. Verificar sus bibliotecas y contratos.
4. Comprobar los certificados de sus demostraciones.
5. Mantener una cadena de confianza versionada.
6. Demostrar progresivamente la preservación semántica de su propio proceso de construcción.

La migración de Rust a Vega no puede reducir las garantías existentes.

No reemplazar el compilador o el núcleo formal actual antes de tener equivalencia, pruebas y garantías suficientes para la nueva implementación.

---

# PARTE IV — INTEGRACIÓN TRANSVERSAL

## 20. RELACIÓN ENTRE LAS NUEVAS CAPACIDADES Y LOS DOS PROYECTOS ANTERIORES

Las tres ampliaciones deben conectarse con:

### Vega Formal Verification

Responsable de:

- Demostrar contratos.
- Comprobar certificados.
- Formalizar semánticas.
- Demostrar preservación de IR.
- Justificar optimizaciones.
- Verificar backends.
- Aportar la base matemática para Verified Bootstrap.

### Vega Developer & Agent Experience

Responsable de:

- Diagnósticos.
- Explicaciones.
- Registro de capacidades.
- Documentación.
- Ejemplos canónicos.
- CLI.
- Interfaces para agentes.
- Accesibilidad de las herramientas formales.

### Vega AI Integration

Responsable de los adaptadores LSP/MCP y de la comunicación con herramientas externas.

### Vega Parallel & Hardware Computing

Responsable de las representaciones y operaciones que permitirán aprovechar el hardware moderno mediante backends y runtimes compatibles.

### Vega Verified Bootstrap

Responsable de fortalecer la cadena de confianza y la reconstrucción de las herramientas del ecosistema.

No se deben mantener arquitecturas desconectadas para cada una.

---

# PARTE V — DOCUMENTACIÓN OBLIGATORIA

## 21. DOCUMENTOS NUEVOS

Revisa primero los documentos que ya existen y evita duplicarlos.

Si no están cubiertos suficientemente, crea documentos canónicos equivalentes a:

- `docs/VEGA_AI_INTEGRATION.md`
- `docs/VEGA_LSP_MCP.md`
- `docs/VEGA_PARALLEL_COMPUTING.md`
- `docs/VEGA_HARDWARE_ACCELERATION.md`
- `docs/VEGA_VERIFIED_BOOTSTRAP.md`
- `docs/VEGA_TRUST_CHAIN.md`
- `docs/ROADMAP_AI_PARALLEL_BOOTSTRAP.md`

Los nombres pueden ajustarse a la convención del repositorio.

### Contenido mínimo de cada documento

**LSP y MCP:**

- Arquitectura.
- Servicios compartidos.
- Protocolos.
- Interfaces.
- Operaciones.
- Seguridad.
- Versionado.
- Integración con DX/AX.
- Criterios de aceptación.

**Computación paralela:**

- Modelo semántico.
- Ownership concurrente.
- Memoria.
- Sincronización.
- API.
- Runtime.
- IR.
- Verificación formal.
- Criterios de aceptación.

**Aceleración por hardware:**

- Targets.
- SIMD.
- CPU multinúcleo.
- GPU.
- Aceleradores.
- Tipos y layouts.
- Transferencias.
- Optimización.
- Equivalencia.
- Certificación.

**Verified Bootstrap:**

- Raíz de confianza.
- Componentes confiados.
- Núcleo formal.
- Certificados.
- Reconstrucción.
- Compilaciones reproducibles.
- Self-hosting.
- Pruebas de integridad.
- Límites de confianza.

## 22. REFERENCIAS CRUZADAS

Actualiza los documentos principales donde corresponda:

- Especificación general.
- Arquitectura del compilador.
- Verified IR.
- Resource SSA.
- Inventario de tipos.
- Contratos de tipos.
- Vega Formal Verification.
- Vega DX/AX.
- Roadmap general.
- Documentación de backends.
- Self-hosting.

No dupliques contratos normativos.

Cada capacidad debe tener una fuente documental canónica y enlaces desde los documentos relacionados.

Incluye una matriz de estado que diferencie:

- Decisión arquitectónica aprobada.
- Contrato especificado.
- Frontend reconocido.
- IR implementada.
- Backend/runtime implementado.
- Certificado formalmente.
- Certificado reproduciblemente.
- Planificado.
- Pendiente.

No presentar capacidades de roadmap como funcionalidades disponibles.

---

# PARTE VI — ORDEN DE EJECUCIÓN Y DEPENDENCIAS

## 23. MOMENTO A: AHORA, MIENTRAS P0 SIGUE ABIERTO

La prioridad continúa siendo cerrar P0.

En este momento debes:

1. Inspeccionar la documentación actual.
2. Integrar las tres ampliaciones con Formal Verification y DX/AX.
3. Crear los documentos complementarios necesarios.
4. Definir arquitectura y contratos.
5. Establecer las dependencias entre fases.
6. Fijar criterios de aceptación.
7. Añadir referencias cruzadas.
8. Comprobar que no existen contradicciones.

No implementes todavía LSP, MCP, paralelismo general, aceleración GPU ni bootstrap formal experimental.

No modifiques código funcional de P0 para adelantar estas capacidades.

Después de documentar, continúa con el cierre real de P0.

## 24. MOMENTO B: DESPUÉS DEL CIERRE DE P0

No inicies fases dependientes de P0 hasta que se haya certificado realmente:

- Auditoría diferencial correcta.
- Paridad funcional C/ASM.
- Fixtures positivos exigidos.
- Fixtures negativos.
- Seguridad de memoria.
- Instrumentación de asignadores.
- Inventario ASM.
- Validaciones completas.
- CI verde.

Una vez cerrado P0, las implementaciones deben empezar conforme a las siguientes dependencias.

### Fase IA-1 — Servicios locales canónicos

Implementar servicios de consulta de símbolos, tipos, documentación, diagnósticos y capacidades, reutilizando Vega DX/AX.

### Fase IA-2 — LSP

Implementar y probar el servidor LSP.

### Fase IA-3 — MCP

Implementar el servidor MCP como adaptador sobre las mismas APIs locales.

### Fase Formal-1 — Núcleo de demostración

Comenzar el núcleo formal conforme al roadmap de Vega Formal Verification.

No inventar un núcleo alternativo ni duplicar el sistema formal existente.

### Fase Parallel-1 — Modelo de paralelismo

Iniciar formalización de la semántica, el modelo de memoria y las reglas de ownership concurrente.

### Fase Parallel-2 — CPU y SIMD

Implementar las primeras operaciones vectoriales y paralelas en subconjuntos controlados.

### Fase Parallel-3 — Matrices y tensores

Integrar las operaciones numéricas y multidimensionales con el roadmap de tipos y cómputo científico.

### Fase Parallel-4 — GPU

Incorporar los primeros targets y operaciones GPU tras completar la representación, los contratos de memoria y las pruebas de seguridad.

### Fase Bootstrap-1 — Núcleo y cadena de confianza

Con el núcleo formal operativo, definir el arranque reproducible y la verificación de certificados.

### Fase Bootstrap-2 — Reconstrucción formal

Demostrar las propiedades de reconstrucción y reducir la base de confianza.

### Fase Bootstrap-3 — Self-hosting verificable

Migrar y reconstruir las herramientas en Vega cuando se cumplan las condiciones formales necesarias.

Las fases pueden desarrollarse en paralelo solamente cuando sus dependencias estén satisfechas y no creen semánticas incompatibles.

No comenzar GPU antes de tener los contratos necesarios de memoria y ejecución paralela.

No declarar Verified Bootstrap antes de disponer del núcleo formal y de las demostraciones de preservación requeridas.

---

# PARTE VII — PRUEBAS Y CRITERIOS DE ACEPTACIÓN

## 25. LSP Y MCP

Las pruebas deberán demostrar:

- Compatibilidad con los protocolos declarados.
- Correcta consulta del proyecto.
- Correspondencia con diagnósticos reales.
- Correspondencia con tipos y firmas reales.
- Información de capacidades actualizada.
- Seguridad de acceso al workspace.
- Rechazo de operaciones no autorizadas.
- Resultados estructurados y versionados.
- Funcionamiento independiente de un proveedor de IA.
- Integración correcta con DX/AX.

## 26. PARALELISMO Y HARDWARE

Las pruebas deberán demostrar progresivamente:

- Ausencia de carreras de datos.
- Validez de movimientos concurrentes.
- Sincronización correcta.
- Liberación correcta de recursos.
- Equivalencia entre ejecución secuencial y paralela cuando el contrato lo exija.
- Preservación de resultados numéricos.
- Correcto uso de SIMD.
- Correctas transferencias CPU/GPU.
- Validación de límites.
- Rechazo de operaciones incompatibles.
- Equivalencia diferencial entre backends que soporten el subconjunto.
- Demostraciones de preservación de las transformaciones formalmente cubiertas.

Los benchmarks sirven para medir rendimiento; no prueban corrección.

## 27. VERIFIED BOOTSTRAP

Las pruebas deberán cubrir:

- Integridad de fuentes y dependencias.
- Reproducción de builds.
- Comprobación de certificados.
- Rechazo de certificados inválidos.
- Verificación de versiones.
- Identificación de artefactos.
- Reconstrucción de herramientas.
- Independencia de los resultados respecto de cachés no confiables.
- Registro de hipótesis.
- Demostraciones de las etapas que se declaren formalmente verificadas.

No declarar cero confianza ni corrección absoluta.

La documentación debe expresar exactamente qué se ha demostrado.

---

# PARTE VIII — REGLAS NO NEGOCIABLES

## 28. RESTRICCIONES

1. No modificar ni debilitar P0.
2. No reemplazar la arquitectura aprobada.
3. No crear semánticas paralelas.
4. No hacer depender el lenguaje de MCP.
5. No hacer depender Vega de un proveedor de IA.
6. No permitir que la IA apruebe sus propias demostraciones.
7. No aceptar optimizaciones que cambien silenciosamente la semántica.
8. No asumir que GPU significa automáticamente código correcto o seguro.
9. No confundir benchmarks con pruebas de corrección.
10. No confundir hashes con demostraciones matemáticas.
11. No afirmar que el bootstrap está verificado cuando solamente es reproducible.
12. No aceptar certificados sin verificación por el núcleo.
13. No ocultar componentes confiados.
14. No iniciar self-hosting formal saltándose las dependencias.
15. No marcar implementaciones futuras como disponibles.
16. No duplicar documentación ni contratos.
17. No crear APIs o comandos de CLI sin definición y pruebas.
18. Mantener la compatibilidad con la semántica común y los tres backends.

---

# PARTE IX — ENTREGA

## 29. TRABAJO QUE NECESITO AHORA

Realiza cambios efectivos en la documentación del repositorio.

No quiero únicamente un informe ni una lista de recomendaciones.

Debes:

- Incorporar las decisiones arquitectónicas de las tres capacidades.
- Crear o actualizar los documentos canónicos.
- Integrarlas con Formal Verification y DX/AX.
- Definir las APIs y protocolos objetivos.
- Definir los modelos de concurrencia y aceleración.
- Definir la cadena de confianza.
- Establecer las dependencias y fases.
- Añadir criterios de aceptación.
- Identificar las partes todavía no implementadas.
- Comprobar que no existan contradicciones con la documentación anterior.

Conserva todos los cambios existentes.

No crees otro PR ni modifiques `main`.

Los cambios documentales pueden incorporarse a la rama y PR existentes conforme al flujo de trabajo autorizado, sin interferir con el cierre de P0.

## 30. CONDICIÓN DE CONTINUIDAD

No quiero que esta misión termine como una idea futura sin compromiso.

Debe quedar como decisión arquitectónica aprobada y conectada al roadmap general.

Cuando P0 esté cerrado, se deberán iniciar las implementaciones según las dependencias establecidas.

Cuando se complete la etapa de Formal Verification, deberá comenzar la evolución hacia Verified Bootstrap.

Cuando los modelos de concurrencia, memoria y tipos estén listos, deberá comenzar la ejecución paralela y aceleración.

Cuando los servicios locales de DX/AX estén operativos, deberá implementarse LSP y MCP.

La implementación será progresiva, pero la visión no vuelve a quedar pendiente de aprobación.

---

# OBJETIVO FINAL

Quiero que Vega evolucione hasta tener:

**1. Un ecosistema nativo para agentes de IA:** LSP, MCP y servicios locales capaces de permitir que humanos y modelos trabajen directamente con el compilador.

**2. Computación de alto rendimiento:** ejecución paralela, SIMD, CPU multinúcleo, GPU y aceleradores, con seguridad y preservación semántica.

**3. Una cadena de confianza verificable:** núcleo formal, certificados, reconstrucción reproducible, bootstrap progresivo y self-hosting verificable.

Todo ello utilizando una sola semántica, una sola arquitectura de IR y las garantías de seguridad que ya hemos aprobado.

**Vega debe poder enseñar a construir software, ayudar a construirlo mediante agentes de IA, demostrar matemáticamente sus garantías, aprovechar el hardware disponible y desarrollar herramientas cuya propia confianza pueda justificarse.**

No quiero tres proyectos separados. Quiero que estas capacidades formen parte de un único ecosistema Vega. y tambien creamos el .md exclusivo con todo eso con su contenido original
