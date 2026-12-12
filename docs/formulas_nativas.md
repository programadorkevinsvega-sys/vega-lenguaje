# Fórmulas nativas, unidades y análisis dimensional

## 1. Objetivo

Vega podrá incluir fórmulas matemáticas establecidas de física, geometría y estadística como definiciones escritas en Vega. El usuario podrá invocarlas con argumentos nombrados y cantidades con unidades. No se pretende crear una lista de funciones codificadas individualmente en Rust ni depender de crates externos para definir el catálogo.

La experiencia de escritura podrá ser de alto nivel; la representación, las reglas numéricas y la ejecución seguirán siendo explícitas, compilables y aptas para C y ASM.

**Estado:** diseño/roadmap. Este documento no declara sintaxis, tipos, fórmulas ni soporte de unidades implementados en v0. Tampoco modifica la fase activa de PR #10.

## 2. Separación obligatoria entre compilador y catálogo

Hay dos componentes distintos:

1. **Infraestructura del compilador:** lexer/parser existentes, resolución de nombres, type checker, motor dimensional, validación de dominios, carga/verificación del catálogo y lowering.
2. **Catálogo de fórmulas:** archivos fuente Vega que contienen definiciones de fórmulas. Agregar o corregir una fórmula debe consistir en editar código Vega del catálogo, no en agregar una función Rust específica.

El catálogo se podrá organizar, cuando comience su implementación, por dominios, por ejemplo:

```text
catalogo/
  ciencia/
    mecanica.lang
    energia.lang
    termodinamica.lang
  geometria/
    figuras.lang
    trigonometria.lang
  estadistica/
    descriptiva.lang
    probabilidad.lang
```

El mecanismo de inclusión podrá usar recursos embebidos como `include_str!`. El compilador carga esos textos, los analiza con el frontend existente y valida cada definición. El formato definitivo de módulos, imports y visibilidad debe respetar la arquitectura de módulos ya aprobada; este árbol es una organización propuesta, no una nueva sintaxis.

## 3. En qué etapa se implementa cada parte

### Etapa A — compilador escrito en Rust (etapa actual del desarrollo)

Mientras el compilador esté implementado en Rust:

- Rust implementa la infraestructura genérica: representación de dimensiones, aritmética dimensional, tabla de unidades, conversiones, diagnóstico, validación de dominios constantes y lowering.
- El parser y el type checker existentes se amplían solo cuando el diseño sintáctico y semántico correspondiente esté aprobado.
- Las fórmulas concretas se escriben en archivos `.lang` del catálogo, no como funciones individuales en Rust.
- El catálogo se embebe/distribuye con el compilador, se analiza y se verifica con el frontend. Una fórmula no verificada no se puede invocar.
- El motor dimensional produce hechos de tipos/unidades para el lowering. No mantiene una semántica alternativa desconectada del frontend.
- Las fórmulas se reducen a operaciones de la Verified IR/Resource SSA común. El backend no vuelve a interpretar la fórmula ni reconstruye ownership o tipos desde AST.
- La implementación en Rust es infraestructura de compilación. No obliga a que cada programa Vega enlace un runtime Rust ni convierte Rust en la implementación final obligatoria de las bibliotecas matemáticas.

En esta etapa no se inicia self-hosting. Tampoco se cambia el orden de la Fase 1.1 ni se interrumpe el trabajo activo de ownership, Resource SSA, String, Drop o backends.

### Etapa B — compilador Vega autoalojado (etapa futura)

Cuando Vega tenga las capacidades necesarias para compilar el propio compilador:

- La infraestructura del compilador actualmente escrita en Rust podrá migrarse/reimplementarse en Vega.
- La migración deberá conservar las mismas reglas dimensionales, diagnósticos, contratos, formatos de catálogo y pruebas de conformidad.
- El catálogo de fórmulas ya estará escrito en Vega, por lo que no necesita traducirse desde Rust ni cambiar de lenguaje.
- La versión autoalojada deberá poder analizar y verificar el catálogo y producir la misma Verified IR/Resource SSA observable que la implementación anterior para los casos certificados.
- La transición se hará por equivalencia diferencial y etapas explícitas; no se reemplaza Rust antes de que la versión Vega compile, pruebe y reproduzca el comportamiento requerido.

**Distinción clave:** Rust es el lenguaje de implementación del compilador durante la Etapa A; Vega será el lenguaje de implementación del compilador durante la Etapa B. Las fórmulas del catálogo son código Vega desde el inicio en ambas etapas.

## 4. Pipeline único

```text
Código Vega + catálogo Vega
          |
          v
Frontend existente
(lexer, parser, nombres, tipos)
          |
          v
Análisis de unidades y dimensiones
          |
          v
Verificación de fórmulas y dominios
          |
          v
Verified IR / Resource SSA
          |
          +-------------------+
          |                   |
          v                   v
      Backend C           Backend ASM
```

El análisis dimensional complementa el frontend; no es un compilador independiente. C y ASM deben preservar una sola semántica y consumir las operaciones verificadas comunes. Si un backend todavía no soporta una operación o tipo, debe rechazarla antes de emitir código. No se permite fallback a AST ni traducción ASM mediante C.

## 5. Dimensiones y unidades SI

La primera base dimensional propuesta utiliza el vector ordenado:

`(m, kg, s, A, K, mol, cd)`

Cada magnitud derivada se representa mediante exponentes asociados a esas siete dimensiones. Ejemplos:

| Magnitud | Exponentes (m, kg, s, A, K, mol, cd) |
|---|---|
| Longitud | (1, 0, 0, 0, 0, 0, 0) |
| Masa | (0, 1, 0, 0, 0, 0, 0) |
| Tiempo | (0, 0, 1, 0, 0, 0, 0) |
| Velocidad | (1, 0, -1, 0, 0, 0, 0) |
| Aceleración | (1, 0, -2, 0, 0, 0, 0) |
| Fuerza | (1, 1, -2, 0, 0, 0, 0) |
| Energía | (2, 1, -2, 0, 0, 0, 0) |
| Potencia | (2, 1, -3, 0, 0, 0, 0) |

Reglas previstas: multiplicar suma exponentes; dividir resta exponentes; sumar/restar exige dimensiones compatibles; potencias multiplican exponentes y raíces los dividen solo cuando la política exacta de exponentes lo permite. La representación de exponentes (enteros o racionales), los límites y el desbordamiento del cálculo dimensional deben especificarse antes de implementar.

Una unidad es una escala/representación de una dimensión. Por ejemplo, metro y kilómetro comparten dimensión, pero requieren un factor de conversión exacto definido. No confundir igualdad dimensional con igualdad de unidad.

## 6. Tipos conceptuales

Tipos candidatos, sujetos a especificación e implementación:

- `Quantity[T, Dimension]`: magnitud numérica con dimensión.
- `Vector[T, Dimension]`: desplazamiento o magnitud vectorial.
- `Point[T, Dimension]`: posición en un espacio dimensional.
- `Angle`: ángulo con reglas de unidad y conversión explícitas.
- Colecciones existentes o planificadas para secuencias de cantidades.

La dimensión debe resolverse en compilación cuando sea estática. No se debe imponer metadato runtime innecesario. Los valores procedentes de fronteras externas pueden requerir validación runtime si su unidad/dimensión no puede demostrarse estáticamente.

## 7. Definiciones y llamadas ilustrativas

La sintaxis final queda pendiente de diseño del parser. Ejemplo conceptual de definición:

```vega
formula fuerza(
    masa: Masa,
    aceleracion: Aceleracion
) -> Fuerza:
    masa * aceleracion
```

Ejemplo conceptual de uso:

```vega
f = fuerza(masa: 10 kg, aceleracion: 2 m/s^2)
```

Estos fragmentos expresan el objetivo de diseño, no una gramática ya implementada. Se debe reutilizar el parser y la gramática de expresiones existentes; no crear un lexer/parser separado. Los argumentos nombrados y literales con unidades solo se incorporan tras definir su gramática, resolución de sobrecargas (si aplica), inferencia y diagnósticos.

## 8. Validación

En compilación, cuando los datos sean conocidos:

- rechazar suma/resta entre dimensiones incompatibles;
- rechazar argumentos ausentes, duplicados, desconocidos o de dimensión incorrecta;
- comprobar que la dimensión del cuerpo coincide con la dimensión de retorno declarada;
- comprobar dominios matemáticos cuando puedan determinarse estáticamente;
- rechazar conversiones sin factor o política definida.

En ejecución, solo cuando dependa de valores dinámicos:

- validar datos externos con unidades declaradas;
- comprobar división por cero y dominios dinámicos;
- devolver errores Vega definidos, sin comportamiento indefinido ni pérdida de ownership.

La estrategia de errores, el overflow y la precisión deben ser coherentes entre C y ASM.

## 9. Normalización, precisión y coste

Se podrá normalizar una cantidad a una unidad canónica (por ejemplo SI) durante la compilación cuando el valor y el factor sean constantes y la conversión sea exacta bajo la política elegida. No se debe prometer que todas las unidades se convierten sin pérdida ni fijar `double` como representación universal.

Antes de habilitar el subsistema se debe decidir:

- representación numérica por defecto y selección explícita de precisión;
- exactitud de factores de conversión y tratamiento de decimales;
- redondeo, overflow, underflow, NaN e infinitos;
- exponentes dimensionales fraccionarios;
- evaluación de constantes y reproducibilidad entre targets;
- qué comprobaciones se borran tras verificación y cuáles deben permanecer en runtime.

Las optimizaciones no pueden cambiar resultados observables ni crear diferencias semánticas C/ASM.

## 10. Catálogo inicial y orden de ampliación

El primer conjunto de fórmulas se limitará a ejemplos verificables como fuerza, velocidad, aceleración, energía y potencia. Después podrán añadirse geometría y estadística por módulos del catálogo. Cada entrada debe declarar parámetros, dimensiones, retorno, dominio y comportamiento de error.

La biblioteca no se considera completa por cantidad de fórmulas. Se habilita por grupos únicamente después de validar el catálogo y ejecutar pruebas de cada fórmula.

## 11. Integración de datos externos

Las APIs podrán declarar entradas con tipo/unidad explícitos. El límite de entrada debe validar estructura, dimensión y unidad y convertir según reglas explícitas. La generación de JSON Schema/OpenAPI podrá publicar tipos, unidades, restricciones y errores; no reemplaza la validación runtime.

No inferir unidades por nombres como `masa`, `distancia` o `temperatura`. La unidad debe formar parte del contrato declarado.

## 12. Criterios de aceptación por etapa

1. Especificación de dimensiones, unidades, conversiones, precisión, overflow y exponentes.
2. Integración con lexer/parser/typeck existentes, con pruebas positivas y negativas.
3. Catálogo Vega embebido, validado con frontend y ampliable sin código Rust por fórmula.
4. Lowering de fórmulas a Verified IR/Resource SSA y verificación antes de codegen.
5. Ejecución C y pruebas de equivalencia; sin fallback AST.
6. Backend ASM para el mismo subconjunto verificado, con resultados equivalentes; rechazo fail-closed fuera del subconjunto.
7. Geometría, estadística y validación de datos externos como incrementos separados.
8. En self-hosting futuro, migración de infraestructura y pruebas diferenciales Rust/Vega antes de sustituir la implementación Rust.

No se marca ninguna etapa como completa sin código integrado, pruebas ejecutables, negativos, revisión de seguridad y CI verde. Este roadmap no autoriza a saltar las fases activas ni a modificar las decisiones actuales de ownership, IR, Resource SSA, Drop o ABI.
