# Arquitectura del compilador Vega

> **Decisión arquitectónica aprobada.** Este documento define la arquitectura objetivo y sus invariantes. Distingue expresamente el diseño aprobado de las partes que ya están implementadas.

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

- El frontend común ya ejecuta los análisis requeridos antes de los backends.
- Existe una especificación formal de IR v0 en [IR_VEGA_V0.md](IR_VEGA_V0.md).
- \`src/verified_ir.rs\` implementa el modelo tipado v0 y un verificador independiente del AST y de los generadores. Comprueba estructura CFG, dominancia SSA, tipos de instrucciones, firmas/modos, ownership de locales, préstamos y análisis de flujo hasta punto fijo. Sus pruebas unitarias positivas y negativas forman parte de \`cargo test\`.
- La verificación es un módulo independiente: **todavía no está conectada a la compilación normal** porque el frontend aún no baja programas Vega a esta IR.
- El backend ASM continúa consumiendo la IR escalar histórica de \`src/ir.rs\`, limitada al subconjunto documentado y a x86-64 Linux/System V/GNU AT&T.
- El backend C existente todavía consume el AST verificado y conserva su generador actual.
- Por tanto, C y ASM todavía no consumen la misma IR semántica verificada. No se debe afirmar que ambos ya están conectados a \`src/verified_ir.rs\`.

La v0 es intencionadamente conservadora: todavía no representa movimientos parciales de campos, agregados con layouts recursivos, Drop glue por tipo, retornos prestados con \`from\`, división/módulo con semántica normativa ni varias capacidades avanzadas. La documentación de IR enumera los límites exactos. No se deben simular mediante punteros genéricos o información perdida.

La transición se hará por etapas pequeñas y verificables:

1. **Especificación y verificador v0:** completados como modelo independiente; ampliar ambos solo con reglas semánticas y pruebas explícitas.
2. **Lowering desde el frontend:** traducir AST y hechos de typeck/ownership a la IR sin recalcular contratos ni debilitar verificaciones. Ejecutar obligatoriamente \`verified_ir::verify\` antes de generar código.
3. **Completar semántica de la IR:** incorporar proyecciones de campos, movimiento parcial, layouts y destrucción recursiva, procedencia \`from\` y lifetimes, operaciones y efectos que aún no estén representados.
4. **Ampliar ASM sobre IR verificada:** portar el subconjunto actual y añadir características gradualmente. Cada tipo u operación necesita lowering, limpieza y pruebas completas para el target/ABI.
5. **Portar C a la misma IR:** hacerlo cuando la IR pueda representar las semánticas que el backend C ya soporta. Mantener pruebas de regresión del backend C y no retirar su ruta actual hasta demostrar equivalencia.
6. **Consolidar ambos consumidores:** retirar las rutas temporales de generación desde AST/IR escalar solo después de demostrar paridad y seguridad por familias de características.

No es necesario modificar ni reutilizar el generador C para avanzar el backend ASM. La migración de C a la IR es una etapa posterior de la arquitectura global, no un requisito para implementar cada nueva instrucción ASM.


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
