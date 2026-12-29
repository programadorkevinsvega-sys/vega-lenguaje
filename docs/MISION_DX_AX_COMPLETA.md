# MISIÓN ARQUITECTÓNICA — VEGA DEVELOPER & AGENT EXPERIENCE (DX/AX)

> **Archivo de la misión original.** Este documento conserva la solicitud y los criterios iniciales. Las especificaciones canónicas y el estado actual se mantienen en los documentos enlazados desde `AGENTS.md` y en el roadmap correspondiente. Si este texto histórico difiere de una especificación canónica posterior, prevalece la especificación canónica; no se debe tratar este archivo como estado de implementación.


# CONSTRUIR UN LENGUAJE DISEÑADO PARA PROGRAMADORES HUMANOS Y AGENTES DE INTELIGENCIA ARTIFICIAL

## 1. VISIÓN Y OBJETIVO PRINCIPAL

Quiero que Vega sea un lenguaje de programación diseñado desde su arquitectura para dos usuarios igualmente importantes:

1. Programadores humanos.
2. Agentes y modelos de inteligencia artificial que escriben, analizan, mantienen, depuran y construyen software.

No quiero simplemente que una IA pueda escribir código Vega.

Quiero que **Vega le proporcione al programador y a la IA todo el conocimiento necesario para construir correctamente cualquier sistema utilizando el propio ecosistema del lenguaje**, sin tener que descubrir las reglas mediante ensayo y error ni depender de buscar ejemplos de otros lenguajes en Internet.

El compilador, los diagnósticos, la documentación, las herramientas, las APIs y los contratos deben explicar de manera precisa:

- Qué permite hacer Vega.
- Qué no permite hacer.
- Por qué una operación está permitida o prohibida.
- Qué reglas deben respetarse.
- Cómo se implementa correctamente una funcionalidad.
- Qué alternativas válidas existen.
- Qué interfaces y bibliotecas están disponibles.
- Qué capacidades están soportadas por cada backend.
- Qué pasos se deben seguir para construir un sistema completo.
- Cómo corregir cada error sin introducir otros problemas.

La experiencia debe estar inspirada en la calidad de los diagnósticos y herramientas de Rust, pero quiero que Vega sea todavía más explícito, didáctico, contextual y útil para agentes de IA.

**El objetivo es que Vega no solo detecte errores: debe enseñar a corregirlos y a utilizar correctamente el lenguaje.**

## 2. NO ALTERAR LA ARQUITECTURA APROBADA

Esta misión es una ampliación independiente de Vega.

Debe conservar íntegramente todo lo aprobado y documentado:

- Un solo lenguaje y una sola semántica.
- Frontend común.
- Sistema de tipos y roadmap aprobado.
- Inferencia de tipos.
- Ownership.
- Movimientos y movimientos parciales.
- Préstamos y lifetimes.
- `String` y `str`.
- Colecciones.
- `Option[T]` y `Result[T,E]`.
- `From` y `?`.
- `Drop`.
- Verified IR.
- Resource SSA.
- Identidades `ValueId`, `OwnerId`, `AllocationId` y `LoanId`.
- Backends C y ASM.
- Futuro backend nativo propio.
- Futuro self-hosting.
- Vega Formal Verification.
- Roadmap científico, matemático y de IA.
- Futuros módulos Vega Web, Vega Data, Vega RPC y Vega Runtime.

No crees un segundo frontend ni una semántica alternativa para facilitar el trabajo de la IA.

No conviertas Vega en un lenguaje dependiente de un modelo específico.

La arquitectura DX/AX debe ser independiente del proveedor de IA, modelo, editor o agente utilizado.

Los mismos contratos, reglas, documentación y herramientas deben servir para cualquier programador o agente compatible.

## 3. PRINCIPIO CENTRAL: LOS ERRORES DE VEGA DEBEN FUNCIONAR COMO TUTORIALES

Esta es una de las partes más importantes de la misión.

Actualmente, los lenguajes suelen mostrar errores que identifican un problema y, en algunos casos, ofrecen una sugerencia.

Quiero que Vega vaya más lejos.

Cada error debe proporcionar información suficiente para que una persona o un agente pueda entender el problema, conocer la regla del lenguaje y corregirlo correctamente.

No debe ser necesario investigar en otras fuentes para comprender un error ordinario de Vega.

### Información obligatoria de cada diagnóstico

Cada diagnóstico debe incluir, cuando corresponda:

1. **Código único de error:** estable y reconocible, por ejemplo `VEGA-E-OWN-001`.
2. **Categoría:** sintaxis, tipos, ownership, préstamos, lifetimes, generics, backend, ABI, FFI, runtime, etc.
3. **Título:** descripción directa del problema.
4. **Ubicación:** archivo, línea, columna y fragmento relevante.
5. **Qué ocurrió:** descripción exacta de lo que intentó hacer el programa.
6. **Por qué es un error:** explicación de la regla que se incumplió.
7. **Qué esperaba Vega:** requisito o condición necesaria.
8. **Qué encontró Vega:** situación real detectada.
9. **Qué está permitido:** operaciones y alternativas válidas.
10. **Qué está prohibido:** operaciones incompatibles con la regla.
11. **Cómo corregirlo:** instrucciones concretas y ordenadas.
12. **Ejemplo incorrecto:** cuando aporte valor didáctico.
13. **Ejemplo correcto:** código Vega que resuelva el problema.
14. **Alternativas:** otras soluciones válidas, explicando sus diferencias.
15. **Documentación relacionada:** referencia exacta a la explicación correspondiente.
16. **Acciones automáticas:** posibles correcciones seguras, cuando se puedan demostrar.

No todos los campos necesitan aparecer siempre en la terminal. Deben existir en el modelo estructurado del diagnóstico, mostrando al usuario la información relevante sin generar ruido innecesario.

### Ejemplo de experiencia deseada

Código incorrecto:

```vega
fn process(text: String) -> Unit:
    consume(own text)
    print(text)
```

El diagnóstico conceptual sería:

```text
error[VEGA-E-OWN-001]:
use of moved value `text`

  --> src/main.lang:3:11
   |
 2 |     consume(own text)
   |                   ---- value moved here
 3 |     print(text)
   |           ^^^^ value used after move

WHY THIS IS INVALID:
String is an owned, non-Copy value.

Passing `text` as `own` transfers its ownership
to `consume`. The original variable can no longer
be read or used after this transfer.

VEGA OWNERSHIP RULE:
A non-Copy value has one active owner.
An ownership transfer invalidates the source.

HOW TO FIX:

Option 1 — Use the value before moving it:

    print(text)
    consume(own text)

Option 2 — Clone explicitly if duplication is intended:

    consume(own text.clone())
    print(text)

WHEN TO USE EACH OPTION:
- Option 1 is appropriate when consumption can happen later.
- Option 2 creates an explicit independent value and
  may allocate memory.

NOT ALLOWED:
- Reusing the moved variable.
- Silently copying the String.
- Restoring ownership without a valid transfer.

LEARN MORE:
  vega explain VEGA-E-OWN-001

Documentation:
  Ownership > Moves > Transfer of owned values
```

El ejemplo es ilustrativo. La implementación deberá usar las reglas y operaciones reales de Vega.

**La explicación debe enseñar la semántica, no limitarse a recomendar que se cambie una línea.**

## 4. SISTEMA CENTRALIZADO DE DIAGNÓSTICOS

No quiero errores construidos de manera improvisada y dispersa por el código.

Diseña un sistema centralizado de diagnósticos que utilicen todos los componentes del compilador.

Debe cubrir:

- Lexer.
- Parser.
- Resolución de nombres.
- Type checker.
- Inferencia.
- Checker de ownership.
- Loans y lifetimes.
- Traits.
- Generics.
- Monomorfización.
- Verified IR.
- Resource SSA.
- Layout y Drop.
- Backend C.
- Backend ASM.
- Futuro backend nativo.
- ABI y FFI.
- Runtime.
- Sistema de paquetes y dependencias.
- Herramientas y bibliotecas estándar.
- Vega Formal Verification cuando se implemente.

Cada diagnóstico debe tener un origen identificable y un código estable.

### Categorías iniciales

```text
VEGA-E-SYNTAX
VEGA-E-NAME
VEGA-E-TYPE
VEGA-E-INFER
VEGA-E-OWN
VEGA-E-BORROW
VEGA-E-LIFETIME
VEGA-E-GENERIC
VEGA-E-TRAIT
VEGA-E-MOVE
VEGA-E-DROP
VEGA-E-RESOURCE
VEGA-E-IR
VEGA-E-BACKEND
VEGA-E-ABI
VEGA-E-FFI
VEGA-E-RUNTIME
VEGA-E-PROTOCOL
VEGA-E-VERIFY
VEGA-E-PROJECT
VEGA-E-DEPENDENCY
```

Los códigos definitivos deben asignarse mediante un registro versionado y sin colisiones.

Los mensajes pueden evolucionar, pero los códigos deben mantener una política de estabilidad y compatibilidad.

## 5. SISTEMA DE DOS FORMATOS: HUMANO Y MÁQUINA

Una IA no debe tener que interpretar texto libre para descubrir qué ha ocurrido.

Todos los diagnósticos deben tener una representación estructurada.

### Salida humana

Debe ser legible y didáctica, con:

- Colores y resaltado de código.
- Ubicación exacta.
- Explicación.
- Regla aplicable.
- Solución.
- Alternativas.
- Enlaces a la documentación.

### Salida para máquinas y agentes

Incorpora un esquema estable y versionado, por ejemplo:

```json
{
  "schema": "vega.diagnostic.v1",
  "code": "VEGA-E-OWN-001",
  "category": "ownership",
  "severity": "error",
  "message": "Use of moved value",
  "primary_span": {
    "file": "src/main.lang",
    "start_line": 3,
    "start_column": 11
  },
  "related_locations": [],
  "explanation": "The value was transferred to another owner.",
  "rule": "Non-Copy values cannot be used after being moved.",
  "expected": "A value with an active owner",
  "found": "A moved value",
  "allowed_actions": [],
  "forbidden_actions": [],
  "fixes": [],
  "documentation": {
    "topic": "ownership.moves",
    "command": "vega explain VEGA-E-OWN-001"
  },
  "context": {
    "language_version": "version",
    "backend": "c",
    "target": "target"
  }
}
```

Este es un modelo conceptual, no un esquema definitivo.

Define un contrato JSON Schema formal, con validación y pruebas de compatibilidad.

La salida estructurada debe contener información suficiente para que un agente pueda analizar el problema sin interpretar frases ambiguas.

También contempla SARIF u otros formatos interoperables cuando aporten valor, sin reemplazar el formato nativo.

## 6. SISTEMA DE EXPLICACIÓN DE ERRORES

Incorpora como objetivo estas herramientas:

```bash
vega explain VEGA-E-OWN-001
vega explain --full VEGA-E-TYPE-003
vega explain --example VEGA-E-BORROW-002
```

Deben proporcionar:

- Explicación breve.
- Regla normativa.
- Causa técnica.
- Ejemplo incorrecto.
- Ejemplo correcto.
- Alternativas.
- Restricciones.
- Documentación relacionada.
- Ejemplos ejecutables.

La explicación debe poder consultarse sin conexión a Internet.

La información canónica debe venir de la distribución de Vega, sus documentos y sus descripciones oficiales de API.

No dependas de páginas externas para explicar las reglas del lenguaje.

Los ejemplos deben corresponder a la versión real del compilador que el usuario está utilizando.

## 7. EL COMPILADOR DEBE CONOCER Y EXPONER SUS CAPACIDADES REALES

Esto es esencial para los agentes de IA.

Un agente debe saber qué puede implementar antes de escribir código.

No puede inferir soporte a partir de que exista un nombre en `typeck`, un archivo de documentación o un tipo registrado.

Necesitamos un registro de capacidades que diferencie:

- Especificado.
- Reconocido por frontend.
- Representado en IR.
- Verificado.
- Implementado en runtime/backend.
- Certificado.
- Parcial.
- Experimental.
- Planificado.
- No soportado.

La consulta de capacidades debe poder responder:

- ¿Existe este tipo?
- ¿Qué operaciones admite?
- ¿Qué firmas tienen sus métodos?
- ¿Qué restricciones genéricas necesita?
- ¿Es propietario o Copy?
- ¿Qué operaciones provocan movimientos?
- ¿Qué requiere préstamo mutable?
- ¿Cómo se destruye?
- ¿Está soportado en C?
- ¿Está soportado en ASM?
- ¿En qué targets funciona?
- ¿Qué limitaciones tiene?
- ¿Qué alternativas están realmente implementadas?

### Comandos conceptuales

```bash
vega capabilities
vega capabilities --format=json
vega capabilities types
vega capabilities type String
vega capabilities type List
vega capabilities backend c
vega capabilities backend asm
vega capabilities target x86_64-linux
```

La información debe proceder del registro real del compilador.

**La documentación, el compilador y la interfaz de agentes no pueden mantener tres catálogos independientes que terminen contradiciéndose.**

Debe existir una fuente canónica de capacidades.

## 8. DOCUMENTACIÓN INTEGRADA Y AUTOSUFICIENTE

Quiero que Vega tenga documentación suficiente para que una persona o agente pueda aprender a construir sistemas completos sin tener que buscar patrones en Laravel, Rust, Python, Go u otros lenguajes para descubrir cómo deben hacerse las cosas en Vega.

La documentación debe enseñar la forma propia de Vega.

Debe abarcar:

### Fundamentos

- Sintaxis.
- Tipos.
- Variables.
- Funciones.
- Traits.
- Generics.
- Ownership.
- Préstamos.
- Lifetimes.
- Movimientos.
- Manejo de errores.
- Pattern matching.

### Desarrollo de aplicaciones

- Organización de proyectos.
- Módulos.
- Bibliotecas.
- Dependencias.
- Configuración.
- Entornos.
- Compilación.
- Testing.
- Debugging.
- Despliegue.

### Backend y sistemas

- HTTP.
- Routing.
- Controllers.
- Middleware.
- Autenticación y autorización.
- Validación de entradas.
- Bases de datos.
- Modelos.
- Consultas.
- Transacciones.
- Migraciones.
- Serialización.
- APIs REST.
- WebSockets.
- Servicios.
- Tareas en segundo plano.

### RPC y protocolos

- Protocol Buffers.
- Verificación de archivos `.proto`.
- Generación de tipos.
- Clientes y servidores gRPC.
- Contratos de servicio.
- Compatibilidad entre versiones.
- Validación de mensajes.
- Gestión de errores y deadlines.

Estas capacidades solo deben marcarse como disponibles cuando tengan implementación real. Las partes planificadas deben aparecer claramente identificadas.

### IA y ciencia

- Tipos numéricos.
- Matrices.
- Tensores.
- Datos multidimensionales.
- Autodiferenciación.
- Procesamiento científico.
- Operaciones paralelas.
- Modelos matemáticos.

### Interoperabilidad

- ABI.
- FFI.
- Bibliotecas nativas.
- C.
- Rust.
- C++ cuando corresponda.
- Contratos y validación de dependencias.

Cada tema debe responder:

1. Qué es.
2. Para qué sirve.
3. Cuándo se utiliza.
4. Cómo se implementa en Vega.
5. Qué reglas debe cumplir.
6. Qué errores pueden aparecer.
7. Qué alternativas existen.
8. Qué capacidades están disponibles.
9. Qué limitaciones tiene.
10. Cómo probarlo.

## 9. EJEMPLOS CANÓNICOS: UNA FUENTE OFICIAL PARA CÓDIGO CORRECTO

No quiero que los ejemplos sean simples fragmentos desactualizados.

Cada funcionalidad importante debe tener ejemplos canónicos:

- Mínimos.
- Completos.
- Avanzados.
- De uso real.
- Positivos.
- Negativos.

Los ejemplos deben poder compilarse y probarse automáticamente cuando la funcionalidad esté implementada.

No documentes código inexistente como si fuera ejecutable.

Cuando una funcionalidad todavía no esté soportada, explica:

- Qué se quiere conseguir.
- Qué falta implementar.
- Qué se puede utilizar actualmente.
- Qué no debe intentarse todavía.

Los ejemplos correctos de Vega serán la referencia oficial para agentes y programadores.

No uses ejemplos de otros lenguajes como si fueran equivalentes semánticos de Vega.

## 10. INTERFAZ ESPECIALIZADA PARA AGENTES DE IA

Quiero que el compilador tenga una interfaz pensada específicamente para herramientas de IA.

No debe ser una API propietaria de un solo proveedor.

Debe ser una interfaz local, determinista y documentada.

### Comandos conceptuales

```bash
vega agent-context
vega agent-context --format=json
vega agent-context --project
vega agent-context --backend c
vega agent-context --backend asm

vega check --format=json
vega build --format=json
vega capabilities --format=json
vega docs search "ownership"
vega explain VEGA-E-OWN-001
```

El agente debe poder consultar:

- Versión de Vega.
- Versión del lenguaje.
- Target.
- Backend.
- Configuración.
- Estructura del proyecto.
- Módulos disponibles.
- Tipos admitidos.
- Bibliotecas disponibles.
- Operaciones soportadas.
- Diagnósticos.
- Contratos y restricciones.
- Tareas pendientes que bloqueen una compilación.

`vega agent-context` debe producir un contexto compacto y actualizado que ayude a modelos con distintas ventanas de contexto.

No debe emitir una cantidad ilimitada de documentos. Debe permitir consultar por módulos, capacidades y temas.

### Protocolo de herramientas

Diseña una interfaz para que agentes externos puedan consultar de forma estructurada:

- Símbolos.
- Firmas.
- Tipos.
- Documentación.
- Capacidades.
- Diagnósticos.
- Dependencias.
- Acciones de corrección.

Evalúa LSP y un posible servidor MCP oficial de Vega como adaptadores.

No hagas que el funcionamiento del lenguaje dependa de MCP ni de un modelo conectado.

El compilador y el CLI deben seguir funcionando completamente de forma local.

## 11. CORRECCIONES AUTOMÁTICAS SEGURAS

Vega debe poder sugerir soluciones y, en determinadas situaciones, ofrecer correcciones automáticas.

Pero hay una regla estricta:

**No puede cambiar silenciosamente la semántica del programa para eliminar un error.**

Cada corrección propuesta debe indicar:

- Qué modifica.
- Por qué corrige el error.
- Qué propiedad conserva.
- Qué consecuencias tiene.
- Si puede aplicarse automáticamente.
- Si requiere aprobación humana.

Clasifica las correcciones:

- Segura y automática.
- Segura, pero requiere confirmación.
- Alternativa manual.
- No existe una corrección automática demostrable.

No introducir `.clone()`, `own`, `mut`, asignaciones, locks, conversiones, boxing o cambios de lifetime solo para silenciar diagnósticos sin explicar el efecto semántico y el coste.

Las correcciones deben preservar las garantías de Vega.

## 12. EXPERIENCIA DE PROYECTO Y RECETAS DE IMPLEMENTACIÓN

Además de aprender el lenguaje, los agentes deben saber cómo comenzar y estructurar sistemas completos.

Define la futura experiencia de:

```bash
vega new my-api --template api
vega new my-service --template grpc
vega new my-cli --template cli
vega new my-project --template fullstack
```

Los nombres y plantillas deben aprobarse y documentarse antes de considerarse comandos disponibles.

El ecosistema deberá poder proporcionar estructuras predefinidas, recetas y configuraciones coherentes para:

- Aplicaciones backend.
- APIs.
- Microservicios.
- gRPC.
- Aplicaciones CLI.
- Procesamiento de datos.
- IA.
- Ciencia.
- Herramientas de infraestructura.

La IA debe poder leer la estructura oficial y conocer:

- Dónde colocar cada componente.
- Cómo declarar una ruta.
- Cómo organizar un servicio.
- Cómo acceder a datos.
- Cómo manejar errores.
- Cómo probar el sistema.
- Cómo configurarlo.
- Cómo compilarlo y desplegarlo.

No es necesario implementar todos estos frameworks ahora, pero sí diseñar la experiencia para que el ecosistema crezca coherentemente.

## 13. INTEGRACIÓN CON VEGA FORMAL VERIFICATION

Esta misión es independiente de la nueva fase de verificación matemática, pero ambas deben complementarse.

La documentación y las herramientas DX/AX deben diferenciar:

- Regla del lenguaje comprobada por análisis estático.
- Propiedad comprobada durante ejecución.
- Prueba unitaria o test diferencial.
- Contrato formal declarado.
- Propiedad demostrada matemáticamente.
- Transformación del compilador formalmente demostrada.

Un diagnóstico nunca debe afirmar que una propiedad está matemáticamente demostrada cuando solamente pasó un test.

Cuando Vega Formal Verification esté implementada, sus resultados y certificados deberán poder consultarse desde la misma interfaz de diagnósticos y agentes.

La IA podrá ayudar a explicar las obligaciones de prueba y proponer demostraciones, pero no podrá aprobarlas.

## 14. CALIDAD DE LA DOCUMENTACIÓN Y DE LOS DIAGNÓSTICOS

Establece requisitos verificables:

1. Cada error público tiene un código único.
2. Cada código tiene una explicación oficial.
3. Cada error dispone de una prueba de formato y contenido.
4. Cada sugerencia de corrección tiene una prueba de validez.
5. Los ejemplos de documentación se compilan cuando corresponda.
6. No existen capacidades descritas como disponibles sin soporte real.
7. Las diferencias entre backends están documentadas.
8. Las respuestas JSON cumplen su esquema.
9. Los códigos de error mantienen estabilidad.
10. Las consultas de documentación funcionan sin conexión.
11. Los agentes pueden obtener capacidades sin interpretar Markdown.
12. Ningún diagnóstico contradice la semántica normativa.

Crea pruebas que detecten diagnósticos sin explicación, códigos duplicados, documentación inexistente, sugerencias inválidas y discrepancias entre capacidades reales y declaradas.

## 15. ORDEN DE EJECUCIÓN: NO INTERRUMPIR P0

Esta misión también tiene dos momentos.

### MOMENTO A — AHORA

Mientras P0 sigue abierto:

1. Inspecciona la documentación actual.
2. Crea la especificación arquitectónica de Vega DX/AX.
3. Define el modelo centralizado de diagnósticos.
4. Define el formato estructurado para agentes.
5. Define el registro único de capacidades.
6. Define el sistema de documentación y ejemplos canónicos.
7. Define el CLI de consulta para agentes.
8. Define el roadmap de implementación.
9. Añade referencias cruzadas desde la especificación general, arquitectura y documentación de tipos.
10. Comprueba que no existan contradicciones con las decisiones vigentes.

Como documentos iniciales, puedes crear:

- `docs/EXPERIENCIA_DESARROLLADOR_AGENTES.md`
- `docs/DIAGNOSTICOS_Y_EXPLICACIONES.md`
- `docs/INTERFAZ_AGENTES_IA.md`
- `docs/ROADMAP_DX_AX.md`

Ajusta los nombres si el repositorio tiene una convención documental mejor.

Durante esta etapa no interrumpas P0 para desarrollar el nuevo CLI, el sistema de diagnósticos o el protocolo de agentes.

Continúa la implementación y certificación de P0.

### MOMENTO B — DESPUÉS DEL CIERRE REAL DE P0

Cuando P0 esté completamente certificado, inicia la implementación de Vega DX/AX siguiendo el roadmap aprobado.

No vuelvas a presentar la misión como una idea pendiente de aprobación.

La puerta de entrada exige el cierre real de P0: auditoría diferencial correcta, paridad funcional, seguridad de memoria, inventario ASM y CI verde.

No declares cerrado P0 para acelerar esta misión.

Después del cierre, implementa por incrementos:

**DX1 — Diagnósticos estructurados y registro centralizado.**

**DX2 — Explicaciones tutoriales y `vega explain`.**

**DX3 — Registro real de capacidades del compilador.**

**DX4 — Documentación canónica y ejemplos ejecutables.**

**AX1 — `vega agent-context` y consultas JSON.**

**AX2 — Consultas de símbolos, firmas, tipos y APIs.**

**AX3 — Integración LSP.**

**AX4 — Adaptador MCP oficial, si su utilidad queda demostrada.**

**DX5 — Quick fixes seguros y recomendaciones contextuales.**

**DX6 — Proyectos, plantillas y recetas oficiales.**

El orden puede ajustarse por dependencias técnicas, pero no se eliminará ninguna capacidad aprobada ni se sustituirá por un simple documento.

## 16. RESTRICCIONES DE CALIDAD

- No debilitar ownership ni los diagnósticos actuales.
- No aceptar código inseguro porque un agente lo haya generado.
- No introducir inferencias semánticas ocultas.
- No depender de Internet para explicar el lenguaje.
- No depender de proveedores particulares de IA.
- No ofrecer ejemplos que el compilador no pueda ejecutar.
- No declarar disponibles APIs solo porque existan en un roadmap.
- No generar documentación duplicada con reglas diferentes.
- No permitir códigos de error sin registro.
- No permitir diagnósticos que oculten la causa real.
- No permitir que una IA se declare a sí misma correcta.
- No convertir los errores en mensajes excesivamente largos cuando una explicación breve sea suficiente.
- La explicación extendida debe estar disponible mediante `vega explain`.
- Los cambios de DX/AX nunca pueden alterar la semántica común de los backends.

## 17. CRITERIO FINAL DE ACEPTACIÓN

Quiero que un programador o un agente pueda iniciar un proyecto Vega desde cero y construir aplicaciones complejas utilizando principalmente las herramientas y la documentación oficial de Vega.

Cuando encuentre un error, debe poder comprender:

- Qué hizo mal.
- Qué regla incumplió.
- Por qué existe esa regla.
- Qué alternativas admite Vega.
- Cómo corregirlo.
- Cómo verificar que la corrección es válida.
- Dónde aprender más.

Cuando necesite una funcionalidad, debe poder consultar al compilador qué está implementado, qué API existe, qué contratos exige y qué limitaciones tiene.

No debería necesitar buscar en Rust cómo resolver un problema de ownership de Vega, ni buscar en Laravel cómo organizar una aplicación Vega, ni buscar ejemplos de gRPC en Go para descubrir las reglas que deberá cumplir Vega.

Podrá consultar otros ecosistemas como referencias, pero **Vega debe tener su propia fuente oficial de verdad, sus propias soluciones, sus propios patrones y su propia documentación**.

## 18. ENTREGA

Realiza los cambios documentales de esta etapa directamente en el repositorio.

No quiero únicamente un informe ni una propuesta abstracta.

Quiero:

- Documentos creados.
- Arquitectura DX/AX incorporada.
- Referencias cruzadas.
- Especificación del sistema de diagnósticos.
- Esquema de salida estructurada.
- Registro de capacidades definido.
- Interfaz para agentes diseñada.
- Roadmap de implementación.
- Criterios de aceptación y pruebas futuras.

Conserva P0 como prioridad mientras esté abierto.

Cuando P0 se cierre, inicia esta fase de implementación conforme al roadmap.

Continúa utilizando la rama y PR autorizados, sin crear otro PR ni modificar `main`. No descartes cambios locales ni sobrescribas trabajo existente.

**OBJETIVO FINAL: Vega debe ser un lenguaje que enseñe a programar correctamente en Vega. Sus errores deben ser tutoriales, sus capacidades deben ser consultables por máquinas, su documentación debe ser autosuficiente y sus herramientas deben permitir que tanto humanos como agentes de IA construyan sistemas completos sin tener que adivinar cómo funciona el lenguaje.**

Vega no debe ser solamente un lenguaje compatible con IA.

**Debe ser un lenguaje diseñado para que la colaboración entre programadores y agentes de IA sea una de sus capacidades fundamentales.**

Y añade también todo este contenido completo como archivo Markdown en el repositorio.
