# MISIÓN — INCORPORAR VERIFICACIÓN FORMAL MATEMÁTICA A VEGA Y PREPARAR SU IMPLEMENTACIÓN DESPUÉS DEL CIERRE DE P0

> **Archivo de la misión original.** Este documento conserva la solicitud y los criterios iniciales. Las especificaciones canónicas y el estado actual se mantienen en los documentos enlazados desde `AGENTS.md` y en el roadmap correspondiente. Si este texto histórico difiere de una especificación canónica posterior, prevalece la especificación canónica; no se debe tratar este archivo como estado de implementación.


## 1. OBJETIVO GENERAL

Quiero incorporar a Vega un sistema de verificación formal matemática inspirado en las ideas de Rattle, AnTT, Lean y otros asistentes de demostración formal.

El objetivo es que Vega pueda ofrecer dos capacidades fundamentales:

**A. Demostrar matemáticamente las propiedades de los programas escritos en Vega.**

**B. Demostrar matemáticamente que las transformaciones realizadas por el compilador preservan la semántica del programa, desde el código fuente hasta el ejecutable generado.**

No quiero limitarme a pruebas unitarias, análisis estático, comprobaciones de tipos ni verificaciones ejecutadas durante el runtime.

Quiero demostraciones matemáticas verificables por un núcleo formal independiente.

Esta será una nueva capacidad transversal y permanente de Vega.

## 2. REPOSITORIO Y RAMA AUTORIZADOS

**Repositorio:**
https://github.com/programadorkevinsvega-sys/vega-lenguaje

**Rama actual:**
`feature/phase-1-1-owner-model-completion`

**PR existente:** #11.

Continúa sobre la rama y el trabajo existentes. Primero consulta su estado real y las modificaciones existentes.

No pierdas cambios locales ni sobrescribas trabajo existente.

No modifiques `main`, no crees otro PR durante el cierre de P0 y no elimines pruebas ni reduzcas criterios de aceptación.

## 3. REGLA FUNDAMENTAL: NO REEMPLAZAR NI ALTERAR LO APROBADO

La verificación formal se agrega a Vega. No sustituye ni elimina ninguna decisión arquitectónica anterior.

Se deben conservar íntegramente:

- Un solo lenguaje y una sola semántica.
- El frontend común.
- El lexer y parser existentes.
- El sistema de tipos aprobado y su roadmap.
- Inferencia de tipos.
- Ownership y propietario único.
- Movimientos y movimientos parciales.
- Préstamos, aliasing y lifetimes.
- `String`, `str` y las colecciones.
- `Option[T]`, `Result[T,E]`, `From` y `?`.
- `Drop` y destrucción determinista.
- Verified IR.
- Resource SSA.
- Los modelos de identidad `ValueId`, `OwnerId`, `AllocationId` y `LoanId`.
- CFG y análisis de flujo.
- Los backends C y ASM.
- El futuro backend nativo propio.
- La futura fase de self-hosting.
- Los planes de Vega Web, Vega Data, Vega RPC, contratos y demás infraestructura.
- Los tipos científicos, matemáticos y de IA.
- La arquitectura común que deben compartir todos los backends.

No se permite introducir una segunda semántica, un segundo sistema de ownership o una IR paralela para facilitar las demostraciones.

La verificación formal debe utilizar y fortalecer la arquitectura existente.

## 4. PRIMERA ETAPA: DOCUMENTAR LA DECISIÓN ARQUITECTÓNICA AHORA

Esta parte debe realizarse mientras P0 continúa abierto.

Crea una documentación formal nueva, organizada y coherente con los documentos actuales.

Como base, incorpora:

- `docs/VERIFICACION_FORMAL.md`
- `docs/SEMANTICA_FORMAL_VEGA.md`
- `docs/ROADMAP_VERIFICACION_FORMAL.md`

Puedes ajustar los nombres si la estructura documental vigente tiene una convención mejor, pero deben existir una especificación arquitectónica, una definición del objetivo de semántica formal y un roadmap de implementación.

### 4.1. Documento de arquitectura: VERIFICACION_FORMAL.md

Debe establecer que Vega tendrá un subsistema llamado:

**Vega Formal Verification**

Su responsabilidad será:

1. Verificar matemáticamente contratos de programas.
2. Comprobar precondiciones y postcondiciones.
3. Comprobar invariantes de bucles y estructuras.
4. Comprobar propiedades de funciones y módulos.
5. Verificar formalmente las transformaciones del compilador.
6. Verificar la preservación de ownership, préstamos, movimientos y destrucción.
7. Verificar las representaciones y operaciones de Resource SSA.
8. Demostrar la equivalencia semántica de los backends.
9. Comprobar certificados matemáticos antes de aceptar una demostración.
10. Mantener un registro explícito de hipótesis y límites de confianza.

Este subsistema debe ser transversal y estar conectado a la compilación y a la IR común.

No debe ser un verificador desconectado que solamente lea documentos o inspeccione el AST.

### 4.2. Documento de semántica: SEMANTICA_FORMAL_VEGA.md

Establece las bases matemáticas necesarias para demostrar las propiedades de Vega.

Debe definir progresivamente:

- Sintaxis formal.
- Juicios de tipado.
- Semántica operacional del lenguaje.
- Estados de ejecución y transiciones.
- Semántica de funciones y llamadas.
- Semántica de estructuras, enums y tipos algebraicos.
- Semántica de propietarios y movimientos.
- Semántica de préstamos y aliasing.
- Semántica de destrucción.
- Semántica de errores y terminación.
- Semántica de operaciones observables.
- Reglas de equivalencia entre representaciones intermedias.

La formalización debe corresponder a las reglas que ya tiene Vega.

No inventes reglas incompatibles con la especificación normativa.

Las partes todavía no formalizadas deben identificarse explícitamente como pendientes.

### 4.3. Documento de roadmap: ROADMAP_VERIFICACION_FORMAL.md

Establece fases, dependencias, entregables y criterios verificables.

La nueva fase no debe comenzar a implementar funcionalidades que interrumpan P0.

Debe quedar expresamente aprobado que, cuando P0 esté certificado y cerrado, se inicia la implementación de Vega Formal Verification.

No dejar esta decisión como una idea opcional ni como una propuesta que requiera volver a discutirla.

## 5. PRIMER NIVEL: CONTRATOS MATEMÁTICOS PARA LOS PROGRAMAS

Vega deberá incorporar gradualmente contratos formales.

Quiero que se definan las siguientes construcciones:

### Precondiciones

`requires`

Expresan las condiciones que deben cumplirse antes de ejecutar una función.

### Postcondiciones

`ensures`

Expresan las propiedades que deben cumplirse al finalizar correctamente la función.

Debe existir una forma inequívoca de referirse al resultado de retorno, por ejemplo `result`.

### Invariantes

Invariantes de bucles, estructuras, colecciones y estados.

### Terminación

Condiciones y variantes que permitan demostrar que una función o un bucle termina cuando se solicite una garantía de terminación.

### Propiedades adicionales

Diseñar soporte futuro para:

- Ausencia de desbordamientos.
- Validez de índices.
- Límites de memoria.
- Propiedades de estructuras de datos.
- Invariantes de recursos.
- Ausencia de estados inválidos.
- Propiedades de concurrencia.
- Propiedades de algoritmos científicos y matemáticos.

Ejemplo de sintaxis conceptual:

```vega
fn max(a: Int, b: Int) -> Int
    requires { true }
    ensures { result >= a }
    ensures { result >= b }
    ensures { result == a || result == b }
{
    if a > b:
        return a
    else:
        return b
```

Este ejemplo es ilustrativo. Antes de implementar la sintaxis, define formalmente el significado de cada contrato y sus obligaciones de demostración.

Un contrato no debe considerarse demostrado porque el compilador lo haya analizado sintácticamente o porque una prueba unitaria haya pasado.

## 6. SEGUNDO NIVEL: NÚCLEO DE DEMOSTRACIÓN MATEMÁTICA

Este componente es obligatorio.

Vega tendrá un núcleo pequeño, independiente y verificable de comprobación de pruebas.

Debe investigar y evaluar arquitecturas como:

- AnTT.
- Lean.
- Coq.
- Isabelle.
- Sistemas de certificados de demostración.
- Núcleos de lógica dependiente y cálculo de construcciones.

No copies un sistema sin comprender sus hipótesis ni implementes precipitadamente un asistente matemático completo desde cero.

Selecciona una arquitectura técnicamente sólida y justificable.

### Requisitos del núcleo

1. Comprobar certificados matemáticos.
2. Rechazar pruebas inválidas.
3. No confiar en el texto de una demostración.
4. No confiar en las respuestas de un modelo de IA.
5. No aceptar una afirmación de demostración sin certificado verificable.
6. Mantener pequeña y auditable la base de confianza.
7. Reproducir los resultados de las verificaciones.
8. Versionar los certificados y sus dependencias.
9. Rechazar axiomas no autorizados o hipótesis no declaradas.

La IA podrá proponer demostraciones, descubrir lemas y ayudar con obligaciones matemáticas.

Pero la IA nunca será el juez de la demostración.

**El núcleo formal será quien compruebe si la demostración es válida.**

La ausencia de un certificado válido significa que la propiedad no está demostrada.

## 7. TERCER NIVEL: DEMOSTRAR LA CORRECCIÓN DEL COMPILADOR

Esta es una de las metas principales y no debe quedar reducida a verificar los programas escritos por el usuario.

Quiero demostrar matemáticamente que cada transformación del compilador preserva la semántica.

La cadena objetivo es:

```text
Código fuente Vega
        |
        v
Lexer y Parser
        |
        v
AST
        |
        v
Análisis semántico y tipos
        |
        v
Representación tipada
        |
        v
Verified IR
        |
        v
Resource SSA
        |
        v
IR de bajo nivel
        |
        +----------------+
        |                |
        v                v
    Backend C        Backend ASM
        |                |
        v                v
  Código C             Código ASM
        |                |
        v                v
 Compilador C       Ensamblador
        |                |
        +-------+--------+
                |
                v
         Ejecutable
```

También se debe contemplar el futuro backend nativo propio.

### Obligación matemática

Para cada transformación debe existir una demostración de preservación semántica.

En términos conceptuales:

\[
\operatorname{Sem}(P)
=
\operatorname{Sem}(T(P))
\]

La igualdad puede requerir una relación de simulación, equivalencia contextual o correspondencia de comportamientos, según la transformación.

No impongas igualdad textual entre IR distintas: define matemáticamente la relación correcta.

Debe formalizarse y demostrarse:

**Lexer y parser:**
- Correspondencia entre fuente y representación sintáctica.
- Rechazo de programas sintácticamente inválidos.
- Preservación de la estructura sintáctica.

**Frontend y análisis semántico:**
- Validez de tipos.
- Corrección de la resolución de nombres.
- Coherencia de firmas.
- Correctitud de la información de ownership.
- Correspondencia entre contratos y programa analizado.

**AST y Verified IR:**
- Preservación de expresiones.
- Preservación del flujo de control.
- Preservación de resultados y errores.
- Preservación de llamadas y retornos.

**Verified IR y Resource SSA:**
- Preservación de valores y tipos.
- Preservación de movimientos.
- Preservación de propietarios.
- Preservación de préstamos.
- Preservación de identidades.
- Preservación de inicialización.
- Preservación de destrucción.
- Ausencia de liberaciones duplicadas y accesos inválidos.

**Resource SSA e IR de bajo nivel:**
- Correspondencia de layouts.
- Representación de valores.
- Representación de instrucciones.
- Semántica de operaciones.
- Gestión de memoria.
- Contratos de llamadas.

**Backends:**
- Correspondencia de llamadas.
- Convenciones ABI.
- Representación de datos.
- Operaciones aritméticas.
- Control de flujo.
- Errores.
- Efectos observables.
- Propiedad y destrucción.

**Ejecutable:**
- Correspondencia entre el comportamiento semántico de Vega y el código realmente ejecutado.
- Hipótesis sobre CPU, sistema operativo, runtime y toolchain claramente declaradas.
- Fronteras FFI expresamente documentadas.

La meta es llegar a una cadena de demostraciones conectadas, no una colección de pruebas aisladas.

## 8. NO CONFUNDIR TRES TIPOS DE GARANTÍAS

La documentación debe diferenciar inequívocamente:

### Nivel 1: compilación verificada por los análisis actuales

El programa pasa por los chequeos de tipos, ownership, préstamos, IR y demás validaciones implementadas.

Esto no equivale a demostración matemática formal.

### Nivel 2: programa matemáticamente verificado

Los contratos y propiedades del programa tienen certificados matemáticos comprobados por el núcleo formal.

### Nivel 3: compilación matemáticamente verificada

Además de demostrar las propiedades del programa, están demostradas las transformaciones relevantes desde la fuente hasta el ejecutable.

No se debe presentar el nivel 2 como si fuera el nivel 3.

Tampoco se debe etiquetar una aplicación como matemáticamente verificada integralmente mientras haya transformaciones relevantes sin demostración.

La documentación debe permitir informar con precisión qué se ha demostrado y qué sigue dependiendo de hipótesis externas.

## 9. CUARTO NIVEL: PRUEBAS DE OWNERSHIP Y SEGURIDAD

La verificación formal debe reforzar el modelo de propietarios que ya estamos construyendo.

Quiero que se puedan formular y demostrar propiedades como:

- Ningún valor tiene dos propietarios exclusivos simultáneos.
- Ningún movimiento deja un valor utilizable en su origen.
- Ningún préstamo mutable incompatible coexiste con accesos incompatibles.
- Ninguna vista sobrevive al propietario del que depende.
- Ningún recurso se destruye dos veces.
- Todo recurso cuya destrucción sea obligatoria tiene una ruta de destrucción válida.
- Los movimientos parciales conservan los campos restantes.
- Los payloads de `Option` y `Result` respetan el estado de la variante activa.
- Las ramas y los bucles preservan los estados de inicialización.
- Las operaciones de colección respetan los límites y la propiedad de sus elementos.

No basta con codificar estos enunciados en tests.

Cuando exista infraestructura formal para ello, se deben acompañar de definiciones y demostraciones matemáticas.

## 10. QUINTO NIVEL: PRUEBAS DE LOS BACKENDS

Se debe conservar la arquitectura de backends que ya aprobamos:

- C.
- ASM.
- Nativo propio en el futuro.

Todos consumen la misma semántica verificada.

La verificación formal tendrá que demostrar que cada backend preserva esa semántica.

Para C y ASM, hay que definir la correspondencia entre código generado y el modelo formal.

Para el futuro backend nativo, la demostración tendrá que llegar a las instrucciones y al formato de ejecutable.

No declarar certificado un backend por tener pruebas diferenciales que comparan salidas.

Las pruebas diferenciales siguen siendo necesarias, pero son evidencia de validación empírica, no sustitutos de una demostración formal.

## 11. HIPÓTESIS Y BASE DE CONFIANZA

No afirmar que todo está formalmente verificado si hay partes confiadas.

Crear un registro explícito de:

- Núcleo formal.
- Semántica de Vega.
- Frontend.
- IR.
- Backends.
- Runtime.
- Biblioteca estándar.
- Asignadores.
- ABI.
- FFI.
- Ensamblador.
- Linker.
- CPU.
- Sistema operativo.
- Toolchains externos.

Cada componente debe tener uno de estos estados:

- Formalmente demostrado.
- Verificado mediante un certificado externo.
- Validado mediante pruebas, pero no demostrado formalmente.
- Confiado como hipótesis.
- Pendiente.

Los contratos FFI y las funciones externas no pueden convertirse mágicamente en demostraciones de seguridad.

Toda hipótesis debe estar identificada y ser consultable.

## 12. INTEGRACIÓN CON IA

Diseña el sistema para que modelos de IA puedan ayudar a:

- Proponer invariantes.
- Encontrar precondiciones.
- Generar lemas.
- Buscar demostraciones.
- Construir certificados.
- Detectar contradicciones en contratos.
- Sugerir correcciones a programas no demostrables.

Pero no permitas que un modelo externo:

- Apruebe por sí solo una propiedad.
- Introduzca axiomas ocultos.
- Falsifique certificados.
- Omita el núcleo de comprobación.
- Cambie las reglas lógicas del lenguaje.
- Convierta una prueba fallida en un resultado positivo.

La confianza debe recaer en el comprobador formal, no en la IA.

## 13. COMPATIBILIDAD CON LOS TIPOS Y ÁREAS FUTURAS DE VEGA

La arquitectura formal debe diseñarse para poder ampliarse posteriormente a:

- Enteros y flotantes de precisión exacta.
- Tipos numéricos avanzados.
- `Float16` y `BFloat16`.
- `Complex`.
- `Rational`.
- `Decimal`.
- `Quantity`.
- `VectorN`.
- `Matrix`.
- `Tensor`.
- `NDArray`.
- Autodiferenciación.
- Colecciones.
- Concurrencia.
- FFI.
- Vega Web.
- Vega Data.
- Vega RPC.
- Protobuf y gRPC.
- Contratos de APIs e infraestructura.

No es necesario implementar estas familias ahora.

Pero los documentos formales deben establecer cómo se incorporarían sin crear sistemas paralelos de semántica y verificación.

## 14. ORDEN DE EJECUCIÓN OBLIGATORIO

Esta misión tiene dos momentos claramente separados.

### MOMENTO A — AHORA, MIENTRAS P0 SIGUE ABIERTO

1. Inspecciona todos los documentos actuales.
2. Incorpora la decisión arquitectónica de verificación formal.
3. Crea los documentos nuevos.
4. Añade referencias cruzadas desde los documentos principales.
5. Asegura que no haya contradicciones con los contratos, tipos e IR ya aprobados.
6. Deja el roadmap formal preparado con sus criterios de inicio.
7. Continúa trabajando en el cierre de P0.

**No detengas la implementación actual para crear el núcleo formal.**

Durante este momento no debes introducir cambios experimentales en el compilador que alteren la semántica, los backends o el pipeline de P0.

Los cambios actuales deben concentrarse en documentación y referencias arquitectónicas, sin modificar código funcional de P0.

### MOMENTO B — DESPUÉS DEL CIERRE REAL DE P0

No basta con que el agente diga que terminó.

El cambio a esta etapa solamente ocurre cuando:

- Todos los fixtures positivos exigidos por la auditoría tienen paridad C/ASM.
- La auditoría diferencial termina con código 0.
- No se han eliminado ni debilitado pruebas.
- `run-security.sh` termina correctamente.
- La instrumentación de memoria cumple sus criterios.
- El inventario ASM exigido está completo.
- CI está verde en el commit correspondiente.
- No quedan bloqueadores del alcance P0.

Cuando todas estas condiciones se cumplan, se inicia automáticamente el trabajo de implementación de Vega Formal Verification.

No se debe esperar a que vuelva a solicitar esta fase.

Si P0 no queda cerrado durante esta sesión, no finjas haber comenzado la implementación formal: deja documentada la puerta de entrada y continúa con P0. Cuando se cierre, la siguiente etapa de implementación será esta.

## 15. ORDEN DE IMPLEMENTACIÓN DE VEGA FORMAL VERIFICATION

Una vez cerrado P0, comienza por incrementos pequeños y demostrables:

### VF1 — Semántica formal mínima

Formalizar un subconjunto real de Vega:

- Literales.
- Variables.
- Funciones.
- Tipos escalares.
- Condicionales.
- Retornos.
- Operaciones aritméticas.
- Contratos.
- Errores.

Definir matemáticamente sus reglas antes de implementar un verificador.

### VF2 — Núcleo formal

Integrar o desarrollar el núcleo de comprobación elegido.

Debe demostrar que acepta pruebas válidas y rechaza pruebas inválidas.

Crear casos positivos, negativos y pruebas de consistencia.

### VF3 — Contratos de funciones

Incorporar gradualmente `requires`, `ensures`, invariantes y obligaciones de demostración en el frontend y la IR común.

### VF4 — Verificación del lowering

Demostrar la preservación semántica de las primeras transformaciones:

- AST a representación tipada.
- Representación tipada a Verified IR.

### VF5 — Resource SSA y ownership

Formalizar las transformaciones de propietarios, movimientos, préstamos, asignaciones y destrucción.

### VF6 — Backend y preservación

Comenzar con un subconjunto acotado de C y ASM y demostrar su correspondencia con la IR.

### VF7 — Cadena integral

Ampliar las demostraciones hasta cubrir la cadena completa, incluidas las fronteras y las hipótesis externas.

### VF8 — Backend nativo y self-hosting formal

Cuando exista el backend nativo propio, incorporar su prueba de corrección.

Cuando Vega alcance self-hosting, trabajar para que la infraestructura de verificación también pueda reconstruirse y verificarse mediante una cadena de confianza formalmente documentada.

Cada fase debe tener entregables, pruebas y criterios de salida verificables.

## 16. REGLAS DE CALIDAD Y NO NEGOCIABLES

1. No declarar demostrada una propiedad que solo tiene tests.
2. No confiar en los resultados textuales de IA.
3. No aceptar certificados sin comprobarlos.
4. No esconder axiomas ni hipótesis.
5. No crear semánticas paralelas para pruebas.
6. No sustituir ownership por una representación más permisiva.
7. No debilitar P0.
8. No eliminar funcionalidades aprobadas.
9. No alterar los tres backends previstos.
10. No presentar el roadmap como implementación terminada.
11. No declarar que el compilador está formalmente verificado cuando el frontend o alguna transformación relevante siguen fuera de la cadena demostrada.
12. Mantener la reproducibilidad de las demostraciones y su vínculo con el commit, la versión de semántica y los artefactos correspondientes.

## 17. ENTREGA DE ESTA MISIÓN

En la etapa actual quiero que realices cambios efectivos en la documentación del repositorio.

No me entregues solamente una explicación de cómo podría hacerse.

Debes:

- Crear los documentos.
- Integrarlos con la arquitectura vigente.
- Añadir referencias cruzadas.
- Incorporar el roadmap y sus condiciones de inicio.
- Verificar que la documentación no contradiga las decisiones existentes.
- Continuar con la implementación P0.

Cuando P0 se cierre, comienza el desarrollo de la nueva fase conforme al orden establecido.

Puedes registrar y subir los cambios documentales a la rama existente y al PR #11 sin crear otro PR, siempre que no interfieras con la implementación activa. No fusiones el PR.

Al entregar el trabajo, indica:
- Documentos creados.
- Documentos existentes actualizados.
- Decisiones arquitectónicas incorporadas.
- Criterios que protegen la compatibilidad con Vega actual.
- Estado real de P0.
- Condición exacta para comenzar VF1.

**OBJETIVO FINAL: Vega debe conservar todo lo que ya es y todo lo que ya está aprobado, pero evolucionar hasta ser un lenguaje en el que se puedan demostrar matemáticamente las propiedades de los programas y la corrección del propio compilador, desde el código fuente hasta el ejecutable.**
