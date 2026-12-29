# Mision: internacionalizacion nativa (i18n) en Vega

> Estado: decision documental aprobada; no implementada.
>
> Esta revision registra la solicitud funcional completa para una implementacion futura. No introduce cambios de codigo, lenguaje, sintaxis, APIs, semantica, dependencias ni certificados de soporte.
>
> La implementacion de i18n debe respetar el orden de trabajo vigente del repositorio: P0 permanece como gate prioritario y las fases DX/AX solo pueden iniciar su implementacion tras el cierre observable de P0.

## Relacion con las fuentes canonicas

Esta mission es historica y conserva el texto completo de la solicitud original. Las normas vigentes estan en:

- [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md), para el alcance de lenguaje y semantica.
- [EXPERIENCIA_DESARROLLADOR_AGENTES.md](EXPERIENCIA_DESARROLLADOR_AGENTES.md), para los principios de DX/AX.
- [DIAGNOSTICOS_Y_EXPLICACIONES.md](DIAGNOSTICOS_Y_EXPLICACIONES.md), para el modelo y los contratos de diagnosticos.
- [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md), para el orden de implementacion y el gate P0.
- [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md) y [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md), para LSP/MCP y las superficies de agentes.

Ante una diferencia entre esta mission y los documentos canonicos anteriores, prevalecen las especificaciones y el roadmap canonicos.

### Fase de implementacion prevista

La internacionalizacion no constituye una nueva fase semantica ni modifica el orden P0. Cuando el gate P0 cierre, el trabajo se distribuye en las fases DX/AX existentes:

- **DX1**: servicio central de mensajes, identidad estable, argumentos tipados, catálogos en inglés/español, fallback, validacion automatizada y diagnosticos localizados.
- **DX2**: explicaciones humanas y ayudas localizadas conservando el codigo de diagnostico.
- **DX3/DX4**: capacidades y documentacion consultables sin traducir nombres ni schemas machine-facing.
- **DX5**: quick fixes localizados sin alterar rangos, texto tecnico ni semantica.
- **DX6**: `vega new --lang`, configuracion local/global, plantillas, README y textos humanos de la CLI.
- **AX3**: mensajes LSP localizados para el programador sobre el mismo core DX.
- **IA-3/MCP**: superficies de agentes y respuestas estructuradas permanecen canónicas en ingles.

El alcance completo de i18n puede requerir mas de una PR. Ninguna PR puede declarar esta funcionalidad disponible solo por añadir traducciones a ejemplos, porque faltaria conectar el registro central, configuracion, CLI, LSP, plantillas y validacion.

## Metadatos de la solicitud

- Repositorio: `programadorkevinsvega-sys/vega-lenguaje`
- Rama indicada: `feature/p0-residual-gates`
- HEAD de referencia recibido: `5f4c9c0`
- Estado Git observado al registrar esta decision:
  - Rama actual: `feature/p0-residual-gates`
  - HEAD observado: `a605c7053144`
  - Working tree limpio al inicio de esta tarea
- Rama de trabajo autorizada: `feature/p0-residual-gates`
- No se modifico `main`.
- No se creo ninguna rama adicional.
- No se fusionaron ramas.
- No se abrio ni modifico ningun PR.
- No se realizo commit ni push.
- No se descartaron ni sobrescribieron cambios locales.

## 1. Objetivo principal

Implementar un sistema completo de internacionalizacion (i18n) en el compilador y ecosistema Vega.

El programador debe poder elegir el idioma de su entorno de desarrollo al crear un proyecto.

Ejemplos:

```bash
vega new mi-backend --lang es
```

El proyecto se crea en español.

```bash
vega new my-backend --lang en
```

El proyecto se crea en ingles.

```bash
vega new my-backend
```

El proyecto se crea en ingles cuando no existe ninguna preferencia global previamente configurada.

**Idioma predeterminado: ingles (`en`).**

El objetivo es que un programador pueda utilizar Vega completamente en español o en ingles, sin cambiar el codigo fuente del compilador, la sintaxis del lenguaje ni las APIs.

La arquitectura debe permitir incorporar otros idiomas posteriormente sin reescribir el compilador.

Esta decision exige una implementacion funcional en el repositorio existente. No es una propuesta ni un informe de auditoria.

## 2. Repositorio y restricciones

Rama de trabajo:

`feature/p0-residual-gates`

HEAD de referencia recibido:

`5f4c9c0`

Antes de trabajar:

1. Comprobar la rama, el HEAD y el estado de Git.
2. Identificar todos los cambios locales existentes.
3. Conservar integramente el trabajo anterior.
4. No sobrescribir ni descartar cambios locales.

Restricciones:

- No modificar `main`.
- No crear otra rama.
- No fusionar ramas.
- No abrir otro PR.
- No descartar cambios existentes.
- No realizar commit ni push sin autorizacion expresa.
- No debilitar pruebas ni controles de calidad.
- No cambiar la semantica del lenguaje por razones de traduccion.
- No duplicar el compilador para cada idioma.

## 3. Seleccion del idioma

Implementar la opcion `--lang` en el comando `vega new`.

Idiomas iniciales:

- `en`: English.
- `es`: Español.

Ejemplos:

```bash
vega new project --lang en
vega new proyecto --lang es
vega new project
```

El sistema debe validar el idioma indicado.

Ante un idioma no admitido, debe presentar un error claro en el idioma disponible correspondiente y mostrar los idiomas admitidos.

Ejemplo:

```text
error: unsupported language 'fr'
help: supported languages are 'en' and 'es'
```

No debe seleccionar silenciosamente un idioma no solicitado.

## 4. Configuracion persistente

El idioma debe guardarse automaticamente en la configuracion de cada proyecto.

Utilizar `vega.toml` o integrar el campo en el sistema de configuracion que ya exista.

Ejemplo en español:

```toml
[vega]
language = "es"
```

Ejemplo en ingles:

```toml
[vega]
language = "en"
```

El idioma seleccionado debe persistir entre sesiones, compilaciones y ejecuciones de comandos.

### Precedencia de configuracion

Implementar una resolucion determinista:

1. Override explicito `--lang` para el comando actual.
2. Idioma configurado en el proyecto.
3. Preferencia global del programador, si existe.
4. Ingles (`en`) como ultimo recurso.

Para `vega new`, guardar en el proyecto el idioma seleccionado explicitamente o heredado de una preferencia global configurada. Si no existe ninguna seleccion, guardar `en`.

Implementar tambien una manera oficial de cambiar la preferencia global y la configuracion de un proyecto.

Ejemplos compatibles con una adaptacion a la CLI existente:

```bash
vega config set language es --global
vega config set language en
```

Adaptar la sintaxis al sistema CLI existente sin crear comandos duplicados o inconsistentes.

Una preferencia global no debe modificar automaticamente la configuracion de proyectos que ya existen.

## 5. Servicio central de internacionalizacion

Implementar un servicio central de localizacion.

No permitir que cada modulo cree traducciones independientes ni utilice condicionales improvisados como:

```rust
if language == "es" {
    "Error de compilacion"
} else {
    "Compilation error"
}
```

El compilador debe utilizar identificadores estables de mensajes y obtener las traducciones mediante un servicio compartido.

La arquitectura debe separar:

- Identidad del mensaje.
- Codigo de diagnostico.
- Argumentos y valores dinamicos.
- Idioma solicitado.
- Catalogo de traducciones.
- Formateo final del mensaje.

Ejemplo conceptual:

```rust
Diagnostic {
    code: "E0301",
    message_id: "type_mismatch",
    severity: Error,
    arguments: {
        expected: "Int",
        found: "String",
    },
}
```

El servicio de localizacion resolvera el mensaje correspondiente en el idioma solicitado.

Utilizar un formato de catalogos mantenible que permita:

- Traducciones completas.
- Argumentos tipados.
- Pluralizacion.
- Interpolacion segura.
- Fallback.
- Validacion automatizada.
- Incorporacion de nuevos idiomas.

Evaluar una solucion consolidada como Fluent antes de implementar un formato propio. Evitar dependencias innecesarias.

## 6. Diagnosticos y errores

Todos los diagnosticos del compilador deben disponer de traducciones completas para ingles y español.

Incluye:

- Errores.
- Advertencias.
- Notas.
- Ayudas.
- Sugerencias.
- Errores de sintaxis.
- Errores de tipos.
- Ownership.
- Borrowing.
- Lifetimes.
- Moves.
- Drop.
- Resource SSA.
- Verificacion de seguridad.
- Errores de C y ASM.
- Errores del backend nativo cuando exista.
- Errores de configuracion.
- Errores de compilacion y ejecucion.

Ejemplo en ingles:

```text
error[E0301]: type mismatch
  --> src/main.vega:12:5
   |
12 | let value: Int = "hello"
   |                 ^^^^^^^ expected Int, found String

help: provide a value of type Int
```

Ejemplo en español:

```text
error[E0301]: incompatibilidad de tipos
  --> src/main.vega:12:5
   |
12 | let value: Int = "hello"
   |                 ^^^^^^^ se esperaba Int, pero se encontró String

help: proporciona un valor de tipo Int
```

Los ejemplos son ilustrativos. Mantener una terminologia española tecnica y coherente en todo el catalogo.

### Reglas obligatorias

1. El codigo `E0301` debe permanecer identico en ambos idiomas.
2. La severidad debe permanecer identica.
3. Los spans deben permanecer identicos.
4. Las notas, sugerencias y relaciones entre diagnosticos deben conservarse.
5. Traducir un mensaje no debe modificar el comportamiento del compilador.
6. Ningun diagnostico debe quedar traducido parcialmente.
7. No debe utilizarse una traduccion generica que oculte informacion tecnica.

Si falta una traduccion, utilizar el ingles como fallback y generar una advertencia de integridad del catalogo durante las pruebas de desarrollo.

## 7. Localizacion completa de la experiencia CLI

El idioma elegido debe aplicarse a todas las interfaces humanas de la CLI:

- `vega --help`.
- `vega --version`.
- `vega new`.
- `vega check`.
- `vega build`.
- `vega run`.
- `vega test`.
- `vega explain`.
- `vega capabilities`.
- Configuracion.
- Instalacion.
- Compilacion.
- Mensajes de progreso.
- Errores de argumentos.
- Advertencias.
- Ayudas.
- Prompts interactivos.
- Resultados de operaciones.

No traducir los nombres oficiales de los comandos, opciones o flags.

Por ejemplo, `vega check` debe continuar llamandose `vega check` en español.

Lo que cambia es el texto presentado por el comando.

## 8. Plantillas y proyectos generados

Cuando se cree un proyecto con `vega new`, las plantillas deben respetar el idioma seleccionado.

Por ejemplo:

```bash
vega new mi-backend --lang es
```

Debe producir:

- Configuracion con `language = "es"`.
- README en español.
- Instrucciones de inicio en español.
- Mensajes de bienvenida en español.
- Documentacion inicial del proyecto en español.

Con:

```bash
vega new my-backend --lang en
```

Los archivos de documentacion generados deben estar en ingles.

### Restricciones sobre el codigo generado

El codigo fuente generado debe utilizar siempre la sintaxis oficial de Vega.

No traducir:

- Palabras reservadas.
- Nombres de tipos oficiales.
- Nombres de funciones de la biblioteca estandar.
- APIs.
- Identificadores requeridos por el lenguaje.

La localizacion de una plantilla no debe producir dos dialectos de Vega.

## 9. LSP y experiencia en editores

Implementar la localizacion de los mensajes presentados por los editores cuando corresponda al proyecto.

Incluye:

- Diagnosticos.
- Hover.
- Mensajes explicativos.
- Signature help.
- Code actions.
- Quick fixes.
- Mensajes de validacion.

Los codigos de diagnostico, posiciones, estructuras y campos del protocolo deben permanecer estables.

El texto de los diagnosticos mostrado al programador puede respetar el idioma configurado en el proyecto.

La comunicacion destinada directamente a agentes de IA debe permanecer en ingles.

## 10. MCP y herramientas para agentes

Mantener ingles como idioma canonico de las superficies machine-facing destinadas a agentes.

Esto comprende:

- MCP.
- Agent context.
- Descripciones de herramientas.
- Nombres de herramientas.
- Parametros.
- Respuestas estructuradas.
- Diagnosticos machine-readable.
- APIs de servicios del compilador.
- Contratos JSON.
- Schemas.
- Identificadores y codigos.

La localizacion para el programador no debe traducir los nombres de campos JSON ni alterar los protocolos.

Siempre que un agente solicite contexto tecnico, debe recibir un contrato coherente en ingles, independientemente del idioma visual del proyecto.

## 11. Documentacion y catalogos

Mantener la documentacion tecnica canonica en ingles.

Cuando corresponda, proporcionar traducciones españolas sincronizadas para los documentos destinados al programador.

No mantener dos especificaciones tecnicas contradictorias.

Crear una estructura clara para los catalogos de idiomas.

Ejemplo:

```text
locales/
    en/
    es/
```

Organizar los catalogos por dominios:

- Mensajes comunes.
- CLI.
- Diagnosticos.
- Ownership.
- Sistema de tipos.
- Sistema de compilacion.
- Pruebas.
- Configuracion.
- Plantillas de proyectos.
- LSP.

Adaptar la organizacion al repositorio real.

Cada identificador de mensaje debe tener una traduccion en ingles y español.

No copiar manualmente traducciones dentro de cada backend.

## 12. Pruebas automaticas

Implementar pruebas reales para comprobar ambos idiomas.

### Creacion de proyectos

Comprobar:

```bash
vega new test-en --lang en
vega new test-es --lang es
vega new test-default
```

Verificar que cada proyecto guarda el idioma correcto y produce los archivos esperados.

### Diagnosticos

Generar errores reales de compilacion en proyectos ingleses y españoles.

Comprobar:

- Mismo codigo de diagnostico.
- Misma severidad.
- Mismo span.
- Mensaje correctamente localizado.
- Misma semantica del error.

### Persistencia

Comprobar que el idioma permanece despues de cerrar y volver a abrir un proyecto.

### Fallback

Introducir un catalogo incompleto en una prueba controlada y verificar el fallback a ingles.

### Compatibilidad

Comprobar que cambiar el idioma no modifica:

- Codigo generado.
- Resultado de los programas.
- IR.
- Ownership.
- Drop.
- Resource SSA.
- Resultado de C y ASM.
- Codigos de diagnostico.
- Contratos JSON.

### Cobertura

Implementar una prueba que compruebe que no existen mensajes visibles sin traduccion.

No aceptar como cobertura suficiente una lista manual incompleta de mensajes.

## 13. Validacion automatica de catalogos

Anadir una herramienta para verificar los catalogos.

Debe detectar:

- Identificadores ausentes.
- Traducciones incompletas.
- Argumentos faltantes.
- Argumentos adicionales invalidos.
- Errores de formato.
- Pluralizacion incorrecta.
- Mensajes duplicados.
- Codigos de diagnostico sin correspondencia.
- Referencias a identificadores inexistentes.

El control debe ejecutarse en CI.

La incorporacion de un diagnostico nuevo debe obligar a proporcionar su traduccion en todos los idiomas oficiales soportados, o fallar la validacion.

## 14. Seguridad y calidad

La localizacion no debe convertirse en una via para introducir errores de formato, inyeccion de mensajes o corrupcion de diagnosticos.

Tratar los argumentos dinamicos correctamente.

No utilizar concatenaciones improvisadas para formar mensajes traducidos.

Asegurar que los mensajes puedan contener Unicode sin alterar los spans ni posiciones del codigo fuente.

Conservar las garantias actuales de seguridad y memoria.

## 15. Validacion general del repositorio

Ejecutar todas las comprobaciones disponibles y conservar las pruebas existentes:

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo build --verbose
cargo build --bin lenguaje
cargo test --all-targets
bash tests/seguridad/run-security.sh
```

Ejecutar tambien:

- Pruebas de creacion de proyectos.
- Pruebas de configuracion global y local.
- Pruebas de traducciones.
- Pruebas de diagnosticos.
- Pruebas de catalogo completo.
- Pruebas de fallback.
- Pruebas de CLI.
- Pruebas LSP.
- Pruebas MCP.
- Validacion de schemas.
- Pruebas de compatibilidad.
- Auditoria de C y ASM.

No reutilizar resultados antiguos como evidencia de esta implementacion.

## 16. Criterios de aceptacion

La implementacion solamente se considera terminada cuando:

- `vega new --lang en` funciona.
- `vega new --lang es` funciona.
- Sin preferencia seleccionada se utiliza ingles.
- El idioma se guarda en el proyecto.
- Existe configuracion global.
- Existe override por comando.
- CLI presenta mensajes en el idioma correspondiente.
- Los diagnosticos estan traducidos completamente.
- La localizacion central funciona.
- Las plantillas respetan el idioma.
- LSP ofrece mensajes localizados para el programador.
- MCP y las interfaces de agentes permanecen canonicas en ingles.
- Los codigos y estructuras tecnicas son estables.
- Los catalogos estan completos y validados.
- CI detecta traducciones faltantes.
- Los tests de ambos idiomas pasan.
- No hay modificaciones semanticas involuntarias.

## 17. Resultado esperado

Al implementar esta decision, informar:

1. Arquitectura i18n implementada.
2. Comandos nuevos y modificados.
3. Funcionamiento de `--lang`.
4. Configuracion local y global.
5. Diagnosticos traducidos.
6. Catalogos y herramientas de validacion.
7. Integracion CLI.
8. Integracion LSP y MCP.
9. Plantillas localizadas.
10. Pruebas ejecutadas y resultados reales.
11. Problemas pendientes con evidencia concreta.
12. Estado final de la mission.

No implementar solamente dos traducciones de ejemplo.

No dejar los mensajes repartidos entre strings ingleses y españoles escritos directamente en el codigo.

**La implementacion futura debe usar una arquitectura central, coherente, extensible y verificable de internacionalizacion para todo Vega.**
