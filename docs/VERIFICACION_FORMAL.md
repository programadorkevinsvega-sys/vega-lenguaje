# Vega Formal Verification

> **Decisión arquitectónica aprobada.** Vega incorporará un subsistema transversal y permanente llamado **Vega Formal Verification (VFV)**. Esta aprobación fija una dirección y un orden de trabajo; no declara implementado el subsistema ni demuestra hoy propiedades de programas o del compilador.

## 1. Propósito

VFV tendrá dos responsabilidades distintas, conectadas por una sola semántica Vega:

1. Comprobar contratos y propiedades matemáticas de programas Vega.
2. Comprobar que las transformaciones del compilador preservan el comportamiento formal del programa, hasta donde alcancen los backends y perfiles demostrados.

El subsistema también debe permitir enunciar y demostrar propiedades del modelo de ownership, préstamos, identidades, inicialización, movimientos, Drop y recursos que ya está construyendo Vega. Sus verificaciones consumirán los resultados canónicos y verificados del pipeline común. No constituirán una IR ejecutable paralela, un segundo checker de ownership ni una semántica alternativa.

## 2. Relación con la arquitectura actual

La fuente normativa de las reglas de Vega continúa siendo [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md). La descripción de la IR y sus invariantes está en [IR_VEGA_V0.md](IR_VEGA_V0.md); el estado de los backends se detalla en [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md). VFV agrega demostraciones sobre esas reglas y representaciones.

```text
Fuente Vega
   │
   ├─ lexer, parser, AST y frontend común
   ├─ nombres, tipos, contratos y ownership
   ├─ Verified IR y Resource SSA canónicas
   ├─ transformaciones verificadas y layouts/Drop
   └─ backend C / backend ASM / backend nativo futuro
          │
          └─ artefactos y obligaciones de preservación

Contratos y propiedades ──> obligaciones matemáticas ──> términos/certificados
                                                         │
                                                         v
                                           núcleo comprobador independiente
```

El modelo matemático que se use para razonar no reemplaza las estructuras del compilador. Cada obligación debe quedar ligada a la versión de semántica, al commit, a la representación canónica y a la transformación concreta que afirma verificar. Una transformación puede introducir una representación distinta; la obligación es probar una relación de simulación o equivalencia adecuada, no igualdad textual de IR.

VFV se conectará a la compilación como gate opcional hasta que su alcance se certifique. En modo requerido por un proyecto, el compilador solo podrá informar una propiedad como demostrada tras comprobar un certificado válido. Un hueco, un certificado ausente o una prueba fallida no se interpretará como éxito. Los modos existentes de Vega y sus resultados actuales no se renombrarán como demostraciones formales.

## 3. Arquitectura del comprobador

### 3.1 Decisión de núcleo

La arquitectura aprobada es **pruebas explícitas comprobadas por un núcleo pequeño de teoría dependiente**, con separación entre búsqueda/elaboración de pruebas y comprobación final. VFV toma como plataforma inicial de producción y comprobación el kernel de Lean 4, versionado y fijado por proyecto. El kernel de Lean, y no el elaborador, las tácticas, un solver ni un modelo de IA, decide si un término de prueba tiene el tipo del teorema declarado.

VFV mantendrá un formato de bundle versionado que incluya los archivos fuente de prueba, el cierre transitivo de imports, el toolchain exacto, el root theorem, la identidad de los objetivos y las versiones/fingerprints de los artefactos Vega a los que se refiere. Un resultado se reproduce volviendo a comprobar el bundle con el kernel fijado. La aceptación exige una política explícita de axiomas: axiomas no autorizados, `sorry`/huecos y extensiones nativas sin declarar invalidan la certificación.

La herramienta de prueba y los asistentes de IA quedan fuera de la base lógica confiada siempre que solo produzcan términos que el kernel vuelve a comprobar. Se diseñará el bundle para permitir comprobadores independientes adicionales y comparación cruzada de certificados. Esos comprobadores aumentan confianza, pero no se presentarán como equivalentes ni se usarán hasta demostrar que comprenden el mismo formato y teoría.

Esta decisión no copia ni adopta AnTT/Rattle como dependencia. Se evaluaron las siguientes arquitecturas:

| Sistema | Aporte considerado | Decisión para Vega |
|---|---|---|
| Rattle / AnTT | Contratos ligados a una IR formal, obligaciones de prueba y demostración de backend; es una referencia arquitectónica directa. | Adoptar esas ideas de separación y trazabilidad, no el compilador ni su semántica. El repositorio se identifica como research preview no mantenida y documenta confianza en kernel rápido, serialización, cachés, extensiones y toolchain; no es una base de producción automática. |
| Lean 4 | Teoría dependiente expresiva, términos comprobables por kernel y ecosistema de bibliotecas y comprobadores independientes. | Kernel inicial de VFV, con versión, imports y axiomas fijados. No se confía en tácticas o elaboradores para validar teoremas. |
| Coq/Rocq | Cálculo de construcciones, términos de prueba y kernel que comprueba términos elaborados. | Alternativa documentada para interoperabilidad futura; no se agrega un segundo formato de fuente o de semántica durante VF1/VF2. |
| Isabelle | Arquitectura LCF y objetos de teorema construidos mediante inferencias protegidas. | Referencia útil para separación entre automatización e inferencias confiables; no será el kernel inicial de certificados de Vega. |
| Certificados de solvers | Permiten que búsqueda especializada quede fuera del comprobador de confianza. | Se admitirán como entradas solo con un verificador formal que reconstruya o compruebe cada paso en la teoría permitida. La respuesta `sat/unsat` de un solver no es por sí misma una prueba. |

La arquitectura concreta de Lean se basa en que un kernel pequeño verifica términos del núcleo mientras elaboradores y tácticas operan fuera de la decisión lógica final ([Lean Reference: kernel](https://lean-lang.org/doc/reference/latest/Elaboration-and-Compilation/#the-kernel)). Lean también documenta comprobadores externos y la necesidad de revisar axiomas e imports ([validación de pruebas Lean](https://lean-lang.org/doc/reference/latest/ValidatingProofs/), [comprobadores externos](https://lean-lang.org/doc/reference/latest/External-Kernels/)). Coq/Rocq sigue una separación análoga entre términos de prueba y kernel ([Rocq Reference Manual](https://rocq-prover.org/doc/v8.12/refman/language/core/index.html)). Rattle/AnTT se usa como referencia, no como evidencia de que Vega ya tiene una ruta formal ([Rattle](https://github.com/anthropics/rattle), [AnTT](https://github.com/anthropics/rattle/tree/main/antt)).

### 3.2 Certificados, reproducibilidad e hipótesis

Un bundle VFV deberá identificar como mínimo:

- Hash del código fuente, commit de Vega, versión de la especificación y versión del modelo semántico.
- Hash/identidad de cada Verified IR, Resource SSA, transformación y objetivo de prueba relevante.
- Versión exacta de Lean, configuración del proyecto, lockfile, imports transitivos y opciones de kernel.
- Teoremas raíz y dependencias, axiomas utilizados y perfil de confianza.
- Target y ABI para teoremas de backend, más las versiones de runtime/toolchain necesarias.
- Estado de comprobación por objetivo, incluyendo fallos y obligaciones abiertas.

No se aceptará un resultado de caché sin validar que su clave incluye todas las dependencias relevantes. El formato debe permitir limpiar cachés y comprobar de nuevo. El vínculo entre una fórmula formal y su afirmación informal es una obligación separada: demostrar el teorema formal no prueba por sí solo que el enunciado modela correctamente la intención del usuario.

## 4. Contratos matemáticos de programas

Las construcciones de abajo quedan **diseñadas para desarrollo futuro**. No forman parte de la sintaxis v0 implementada. Antes de admitirlas en código Vega, [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) debe definir su alcance y el compilador debe generar obligaciones que el núcleo compruebe.

- `requires { P }`: precondición sobre los argumentos y estado de entrada. En cada llamada Vega, el caller debe demostrar `P` bajo su contexto; no basta con ejecutar una comprobación dinámica.
- `ensures { Q }`: postcondición sobre la salida normal. `result` denota de manera inequívoca el valor retornado; los parámetros se interpretan según la semántica de Vega y sus modos. El callee debe probar `Q` desde `P`. Un `Result` retornado es un valor de salida que la fórmula puede inspeccionar; no se equipara un `Err` con panic ni con retorno normal sin definirlo expresamente.
- Invariantes de bucle: proposiciones verdaderas antes de la primera iteración y preservadas por cada iteración; el estado de salida se deriva del invariante y la condición de salida.
- Invariantes de tipo/estructura/colección: propiedades mantenidas por constructores y operaciones mutables en puntos especificados de observación. No autorizan a saltar checks, Drop o restricciones de aliasing.
- Terminación: una garantía total requiere una variante bien fundada que disminuya estrictamente en cada transición pertinente. Sin variante y prueba, una función puede tener garantía parcial de seguridad/retorno sin garantía de terminación.

Propiedades de overflow, índices, memoria, estados válidos, recursos, concurrencia y cómputo científico se expresarán como teoremas sobre la semántica definida. Las comprobaciones runtime pueden seguir existiendo como defensa, pero no convierten una propiedad en matemáticamente demostrada. La falta de prueba produce estado **no demostrada**, no una garantía tácita.

## 5. Pruebas del compilador

Cada etapa tendrá una relación matemática apropiada entre entrada y salida. Los teoremas de preservación deben cubrir, progresivamente:

1. Fuente UTF-8, lexer, parser y AST: teorema explícito source→tokens→AST sobre gramática/versiones fijadas, precedencia/asociatividad, rechazo de entradas inválidas, spans y diagnósticos; la representación de posiciones (bytes/Unicode/UTF-16) debe quedar definida por contrato.
2. Resolución, typeck y ownership: preservación de nombres y firmas, derivaciones de tipos, hechos de acceso, modos, LoanId y estado de propietarios. Un programa aceptado satisface el juicio que el modelo atribuye a su AST.
3. AST a Verified IR: valores, evaluación, efectos, control de flujo, retornos y errores.
4. Verified IR a Resource SSA: tipos, ValueId/OwnerId/AllocationId/LoanId, ubicación, inicialización, movimiento, préstamo, mutación, propagación y Drop.
5. Resource SSA a IR low-level: layouts, offsets, operaciones, llamadas, aritmética, límites y efectos observables.
6. IR a C y ASM: correspondencia de control y datos, ABI, errores/traps, asignación, aliasing, propiedad y destrucción bajo target/runtime declarados.
7. Toolchain a ejecutable: traducción C/ASM, ensamblado, linking, loader y ejecución según modelos explícitos de ABI, CPU, sistema operativo y bibliotecas.

La cadena puede utilizar simulación hacia adelante y hacia atrás, refinamiento o equivalencia contextual. Para afirmar equivalencia total se requieren ambos sentidos en el dominio reclamado. Si una etapa externa o una frontera FFI no tiene modelo demostrado, la conclusión debe limitarse y nombrar la hipótesis.

## 6. Ownership, recursos y seguridad formal

La semántica formal debe representar, como mínimo, un estado con bindings, valores, identidad, tipo, estado de inicialización y asignaciones; una tabla de propietarios; proyecciones de campos/variantes; préstamos y LoanId; y una pila o estructura que permita especificar destrucción. Resource SSA conserva las identidades actuales como la referencia de implementación. El formalismo no puede regenerarlas ni sustituirlas por punteros sin tipo.

Las familias de teoremas previstas incluyen:

- Exclusividad de dueño para valores propietarios vivos.
- Move transfiere identidad, invalida la fuente y no deja un segundo uso válido.
- Préstamos compartidos/mutables respetan exclusividad, aliasing, origen y vida.
- Las vistas no sobreviven a su origen, salvo que una regla `from` formal lo pruebe.
- Cada Drop requerido ocurre exactamente una vez por camino aplicable; no hay doble liberación ni fuga en las garantías declaradas.
- Un movimiento parcial afecta solo la proyección movida y mantiene los estados de sus hermanos.
- Solo el payload de la variante activa está inicializado y puede leerse o destruirse.
- Uniones y ciclos de CFG preservan invariantes de inicialización/préstamos; terminación requiere prueba aparte.
- Operaciones de List/Map y asignadores mantienen identidad, capacidad, límites y propiedad de elementos.

Estas son metas de formalización, no teoremas ya probados. Los tests, fuzzing, sanitizers y oráculos actuales siguen siendo necesarios como validación empírica; no son certificados formales.

## 7. Base de confianza y niveles de garantía

Todo informe de VFV debe publicar un perfil de confianza consultable. Estados permitidos:

| Estado | Significado |
|---|---|
| Formalmente demostrado | El objetivo y sus dependencias tienen una demostración aceptada por el kernel registrado. |
| Certificado externamente | Un verificador externo identificado aceptó un certificado y se declara su alcance. |
| Validado por pruebas, no demostrado | Hay evidencia empírica reproducible; no existe prueba formal del objetivo. |
| Hipótesis confiada | Se requiere confiar en la semántica/comportamiento de una frontera o componente nombrado. |
| Pendiente | No hay evidencia suficiente o la formalización no está hecha. |

El registro incluirá kernel, semántica y enunciados, frontend, IR/transformaciones, cada backend, runtime, biblioteca estándar, asignadores, ABI, FFI, compilador C/ensamblador/linker, CPU y sistema operativo. FFI jamás se considera demostrada por su declaración o manifiesto. Cualquier capacidad externa queda limitada por su contrato, evidencia y modelo.

Los tres niveles se informan separados:

1. **Compilación con los análisis actuales:** pasa los gates implementados de Vega. No equivale a demostración matemática.
2. **Programa matemáticamente verificado:** el contrato/propiedad especificado del programa tiene prueba válida; esto no demuestra todo el compilador ni el ejecutable.
3. **Compilación matemáticamente verificada:** además, las transformaciones relevantes hasta el artefacto ejecutado tienen pruebas conectadas y las hipótesis externas están declaradas. No se permite esta etiqueta si una transformación relevante permanece sin probar.

La IA puede sugerir fórmulas, invariantes, lemas o términos de prueba. No puede aprobar, alterar la lógica, ocultar axiomas, cerrar metas sin certificado ni cambiar un fallo a éxito. El núcleo decide; el reporte incluye el certificado comprobado y su procedencia.

## 8. Compatibilidad y extensibilidad

VFV se ampliará usando la misma semántica y los mismos tipos canónicos de Vega. Las futuras familias numéricas (`Float16`, `BFloat16`, `Complex`, `Rational`, `Decimal`, `Quantity`, vectores, matrices, tensores y NDArray), autodiferenciación, colecciones, concurrencia, FFI, Web, Data, RPC, Protobuf/gRPC, contratos de APIs, backend nativo y self-hosting requieren definir sus dominios, operaciones y efectos en la semántica común y probar las transformaciones que los consumen. No se crean dialectos o lógicas por área.

El ecosistema de adaptadores LSP/MCP se conecta mediante [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md); paralelismo y hardware mediante [COMPUTACION_PARALELA_VEGA.md](COMPUTACION_PARALELA_VEGA.md) y [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md); la extensión hacia la confianza de las herramientas mediante [VEGA_VERIFIED_BOOTSTRAP.md](VEGA_VERIFIED_BOOTSTRAP.md) y [VEGA_TRUST_CHAIN.md](VEGA_TRUST_CHAIN.md). Estas áreas no crean un kernel o una semántica adicional.

La implementación inicial de VFV usa tooling host en Rust y kernel Lean 4 fijado según [IMPLEMENTATION_LANGUAGE_POLICY.md](IMPLEMENTATION_LANGUAGE_POLICY.md). La selección de Lean no demuestra la corrección de su kernel/binario/toolchain: estos permanecen explícitos en la base de confianza.

## 9. Estado actual

En el estado de esta decisión, Vega tiene análisis y verificadores implementados con evidencia de tests y CI, Verified IR y Resource SSA en los subconjuntos documentados, y backends con límites propios. No hay sintaxis `requires`/`ensures`, núcleo VFV integrado, certificados formales de usuario ni cadena de preservación demostrada de frontend a ejecutable. Por tanto, Vega está en el nivel 1 para las capacidades observadas y pendientes de alcance; no debe presentarse como nivel 2 o 3.

La implementación de VFV está bloqueada por orden de trabajo hasta el cierre real de P0 según [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). Cerrado P0, el siguiente trabajo inicia automáticamente por VF1; la decisión arquitectónica no vuelve a quedar a aprobación discrecional.

Las interfaces DX/AX deben mostrar la diferencia entre análisis, tests y certificados de VFV; no deben elevar un test a demostración. Esa integración de resultados se describe en [EXPERIENCIA_DESARROLLADOR_AGENTES.md](EXPERIENCIA_DESARROLLADOR_AGENTES.md).
