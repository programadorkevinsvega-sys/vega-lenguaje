# Roadmap de Vega Formal Verification

> **Compromiso de secuencia aprobado:** Vega Formal Verification (VFV) es una fase de implementación comprometida. Mientras P0 esté abierto, se trabaja solo en su arquitectura/documentación y se continúa P0. Al satisfacer íntegramente el gate de cierre de P0, la siguiente fase comienza automáticamente en VF1; no requiere volver a decidir si se implementa.

La arquitectura y los perfiles de garantía están en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md). La base matemática está en [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md). La especificación normativa de lenguaje continúa siendo [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md).

La dependencia posterior entre VFV, concurrencia/hardware y Verified Bootstrap está en [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md). Bootstrap no sustituye este roadmap: depende de su kernel y de certificados operativos.

La propuesta de OOP opcional y sus contratos de compilador están en
[OOP_VEGA.md](OOP_VEGA.md), [OOP_ARCHITECTURE.md](OOP_ARCHITECTURE.md) y
[ROADMAP_OOP.md](ROADMAP_OOP.md). OOP no está implementado. Sus obligaciones
formales se registran abajo sin alterar el gate P0 ni iniciar VFV/OOP antes de
las dependencias establecidas.

El diseño del [Vega Automatic Testing Engine](AUTOMATIC_TESTING_VEGA.md) y su
[roadmap](ROADMAP_AUTOMATIC_TESTING.md) registran evidencia ejecutable y
trazabilidad futura, no un kernel ni certificados. TEST no renumera VF1–VF8:
un test, fuzzing, cobertura o ejecución diferencial no cambia por sí solo el
estado de una obligación formal.

## 1. Puerta de entrada: cierre real de P0

VF1 **no inicia** mientras no haya evidencia sobre el commit de cierre que cumpla todos estos criterios:

1. Todos los fixtures positivos obligatorios de la auditoría se compilan y ejecutan con paridad C/ASM en su subconjunto declarado.
2. `python3 tests/seguridad/audit_accepted_backends.py` termina con código 0, sin casos aceptados por un solo backend ni etiquetas positivas falsas.
3. `bash tests/seguridad/run-security.sh` termina con código 0.
4. El inventario ASM es exhaustivo respecto de Resource instructions/values/terminators/types, se ejecuta antes de emitir y toda entrada `Supported` corresponde a un lowering real; todo lo demás se rechaza.
5. Instrumentación de memoria cumple los umbrales del script: cero recursos vivos y cero operaciones inválidas, con contadores balanceados en ambos backends donde aplique.
6. No se quitaron ni relajaron fixtures, pruebas, gates o criterios de aceptación.
7. CI está verde en el commit concreto: gates quality, ABI, ejemplos y seguridad requeridos por la configuración vigente del PR #11.
8. No quedan bloqueadores del alcance P0 ni afirmaciones de paridad fuera de evidencia diferencial.

Hasta que esto ocurra, el estado es **P0 abierto** y el roadmap VFV solo tiene trabajo documental. No se inicia un núcleo, se cambia el parser ni se agrega sintaxis de contratos como trabajo lateral.

## 1.1 Coordinación de OOP y Automatic Testing con VFV

El orden entre estas fases es:

1. Mientras P0 esté abierto, VF1 no comienza. Pueden mantenerse documentos y
   diseños de OOP/TEST, pero no se inician sus milestones formales ni su
   implementación.
2. Al cerrar P0, VF1 comienza automáticamente. Los milestones de diseño
   OOP-0 y TEST-0 pueden avanzar en paralelo con VF1 únicamente si ya se
   cumplen las condiciones de entrada propias de sus roadmaps. Son trabajo de
   diseño: no modifican código de producción ni la semántica que VF1 formaliza.
3. La gramática, especificación normativa y fuentes usadas por VF1 quedan
   fijadas por versión/revisión. Un cambio de diseño que afecte ese alcance no
   puede incorporarse silenciosamente mientras VF1 lo formaliza; debe esperar
   a que VF1 cierre su baseline o rebaselinar explícitamente su alcance antes
   de aceptar la prueba.
4. OOP-1 y TEST-1, los primeros milestones de implementación de esas fases,
   pueden comenzar solo después de que VF1 haya cerrado, su respectivo
   OOP-0/TEST-0 haya salido y las puertas de entrada específicas sigan
   satisfechas en la revisión de inicio. No es necesario esperar VF2–VF8
   completos para empezar código; las afirmaciones formales de cada feature
   siguen bloqueadas hasta completar las fases VF que le correspondan.
5. Si un cambio posterior de OOP/TEST afecta una frontera que una fase VF
   activa está probando, se coordina una actualización explícita de alcance y
   fingerprint; no se considera automáticamente cubierto por un teorema
   anterior.

Esta regla permite avanzar diseño después del gate común de P0 sin desplazar
VF1, y evita que implementaciones OOP/TEST alteren a mitad de trabajo el
baseline formal del lenguaje. Los detalles de entrada y salida permanecen en
[ROADMAP_OOP.md](ROADMAP_OOP.md) y
[ROADMAP_AUTOMATIC_TESTING.md](ROADMAP_AUTOMATIC_TESTING.md).

### Registro inicial de obligaciones formales pendientes

Este registro no es un gate adicional de P0: la implementación de las demostraciones comienza después del cierre técnico de P0. Los estados son obligaciones arquitectónicas, no teoremas generados ni certificados.

| Obligación | Estado | Hipótesis/límite actual | Fase objetivo |
|---|---|---|---|
| Fuente UTF-8 → tokens → AST | Pendiente | Gramática, lexer/parser y posiciones/spans aún no están conectados a un kernel. | VF1 |
| Frontend tipado/ownership → Resource SSA | Pendiente | El lowering y los verificadores tienen tests, pero no una prueba matemática de preservación. | VF4/VF5 |
| Resource SSA → Resource low-level | Pendiente | Hay verificación estructural y reconstrucción determinista; no es un certificado formal. | VF5 |
| Low-level IR → C/ASM | Pendiente | La auditoría diferencial es evidencia empírica; se limita a los targets/subconjuntos probados. | VF6 |
| Artefacto → comportamiento ejecutado | Pendiente | Runtime, ABI, toolchain, assembler/linker, CPU y OS conservan hipótesis externas explícitas. | VF7 |

### Registro de obligaciones formales de OOP

Estas obligaciones solo adquieren un dominio y un teorema cuando la semántica
OOP correspondiente sea aprobada e implementada. Mientras tanto cada fila es
**pendiente**, no una garantía existente.

| Obligación | Estado | Contrato/hipótesis que deberá formalizarse | Fase objetivo |
|---|---|---|---|
| Preservación de layout de clases | Pendiente | Layout especializado por target, tamaño, alineación, campos, padding y metadata. | VF4/VF5 |
| Correctitud del layout de herencia | Pendiente | Base subobject, offsets y conversiones de vistas preservan representación y acceso. | VF4/VF5 |
| Inicialización de constructores | Pendiente | Un objeto solo escapa tras satisfacer todos sus invariantes. | VF4/VF5 |
| Limpieza por fallo de constructor | Pendiente | Cada subobjeto ya inicializado se destruye exactamente una vez en el orden aprobado. | VF5 |
| Soundness del control de acceso | Pendiente | Resolución de visibilidad coincide con reglas de módulo, clase y herencia, incluida compilación separada si se soporta. | VF4 |
| Correctitud de method dispatch | Pendiente | Una llamada dinámica selecciona la implementación verificada y preserva firma/modos del receptor. | VF4/VF6 |
| Correctitud de interface dispatch | Pendiente | Descriptor/tabla y método satisfacen la interfaz y su firma object-safe. | VF4/VF6 |
| Herencia de interfaces y defaults | Pendiente | Grafo acíclico, sustituciones, constantes heredadas y resolución inequívoca de defaults respetan el contrato aprobado. | VF4/VF5 |
| Compatibilidad de overrides | Pendiente | Firma, retorno, visibilidad, genéricos, receiver mode y efectos satisfacen la regla aprobada. | VF4 |
| Condiciones de substitutability | Pendiente | Conversión derivada→base conserva operaciones permitidas, ownership, errores y comportamiento especificado. | VF4/VF5 |
| Seguridad de downcast | Pendiente | Cast checked solo tiene éxito para un tipo dinámico compatible y mantiene duración/propiedad. | VF4/VF5 |
| Refinamiento de pruebas de tipo | Pendiente | La rama exitosa de un type test/pattern establece solo una vista compatible y conserva modo/lifetime; fallo no altera el valor. | VF4/VF5 |
| Seguridad de atributos/metadata | Pendiente | Metadatos de compile time están validados y no otorgan permisos, confianza, efectos ni cambios ABI no verificados. | VF4 |
| Seguridad de clases/tipos locales y anónimos | Pendiente | El modelo de tipo local/implementación anónima o su equivalente aprobado preserva identidad/dispatch, capturas, lifetimes y destrucción sin escapes inválidos. | VF4/VF5 |
| Semántica de manejo de errores OOP | Pendiente | El mecanismo Vega elegido preserva propagación, recuperación/selección de handler y limpieza exactamente una vez; cualquier constructo de handler/unwind se representa y verifica explícitamente. | VF4/VF5/VF6 |
| Preservación de ownership | Pendiente | Identidad del dueño, movimientos, préstamos, aliases y temporales sobreviven cada llamada/vista OOP. | VF5 |
| Orden de destrucción de objetos | Pendiente | Campos, clase derivada y bases se destruyen exactamente una vez conforme al orden aprobado. | VF5 |
| Preservación de identidad de objeto | Pendiente | La identidad lógica elegida no depende de dirección ni se duplica/reutiliza incorrectamente. | VF5 |
| Contratos de operaciones comunes | Pendiente | Igualdad/hash, formato textual y clonación preservan sus axiomas/effects, ownership, identidad y fallos aprobados. | VF4/VF5/VF6 |
| Correctitud de especialización genérica | Pendiente | Sustitución de tipos preserva límites, métodos, layouts y planes Drop. | VF4/VF5 |
| Preservación en cada transformación IR | Pendiente | Cada lowering/refinement conserva jerarquía, dispatch, inicialización, ownership y Drop. | VF4/VF5 |
| Equivalencia semántica de backends | Pendiente | C y ASM implementan el mismo subset OOP bajo perfiles target/ABI declarados. | VF6 |

`vega proof status --format=json` informa estas obligaciones como `pending`, kernel `not-integrated` y sin digest de certificado. Ningún test, auditoría, build o respuesta de IA cambia ese estado a `checked`.

## 2. Fases de implementación

| Fase | Dependencias | Entregables | Criterio de salida |
|---|---|---|---|
| VF1 — Refinamiento fuente→tokens→AST y semántica mínima | Gate P0; versión de ESPECIFICACION_V0, gramática y lexer/parser identificados. | Teoría Lean reproducible que incluye (a) bytes UTF-8 → tokens → AST para el subconjunto fijado, (b) reglas léxicas/sintácticas y precedencia/asociatividad, (c) rechazo de entradas inválidas y semántica de diagnósticos/spans, y (d) semántica de literales, variables, funciones, tipos escalares, condicionales, retornos, aritmética y errores. | Teoremas de correspondencia source→tokens→AST ligados a la gramática y al lexer/parser reales/versionados; casos positivos/negativos, spans exactos y traducción de posiciones definida; imports/axiomas auditados y pruebas reproducibles. No reclamar cobertura fuera del subconjunto formalizado. |
| VF2 — Núcleo y bundles | VF1. | Integración de kernel Lean 4 fijado; formato/versionado de bundle, raíz theorem, lock/imports, fingerprint de fuentes/artefactos, política de axiomas; CLI/CI de rechecking. | Certificado válido aceptado; certificados mal tipados, editados, con huecos o axiomas fuera de allowlist rechazados; repetición limpia sin depender de caché no validada. |
| VF3 — Contratos de funciones | VF2 y semántica de contratos aprobada en SEMANTICA_FORMAL_VEGA. | Diseño final de `requires`, `ensures`, `result`, invariantes y variantes; traducción a obligations y evidencia de llamada/callee. | Casos positivos y negativos, precondiciones de callers, postcondiciones en retornos, invariantes preservados y terminación solo con variante probada; integración frontend/IR común sin checker paralelo. |
| VF4 — Preservación de lowering | VF1/VF2. | Correspondencia formal del AST/representación tipada con Verified IR; pruebas de nombres, tipos, flujo, retornos, errores y operaciones del subset. | Teoremas comprobados y ligados al lowering real/versionado; alteraciones deliberadas del lowering hacen fallar las obligaciones. |
| VF5 — Resource SSA y ownership | VF4 y modelo de ownership vigente. | Modelo de estado formal y teoremas de ValueId/OwnerId/AllocationId/LoanId, move, préstamos, alias, inicialización, proyecciones, Option/Result, Drop y colecciones por subset. | Propiedades demostradas para subset explícito y contraejemplos rechazados; correspondencia con el CFG/Resource SSA canónicos. Las áreas no implementadas permanecen fuera del dominio. |
| VF6 — Backend C y ASM | VF5; perfiles ABI/target enumerados. | Simulación/equivalencia formal de subconjuntos de C y ASM contra IR, incluyendo layouts, operaciones, control, ABI, errores y destrucción. | Teoremas por perfil/subset con hipótesis de toolchain/runtime explícitas; no se usa comparación diferencial como sustituto. |
| VF7 — Cadena integral | VF4–VF6 y modelo de runtime/toolchains/fronteras. | Cadena conectada fuente → ejecutable, registro de trust base, límites FFI/externos y certificados por commit/artefacto. | Cada borde relevante reclamado tiene preservación probada o hipótesis visible; el reporte no etiqueta integralmente un programa si queda un borde sin demostrar. |
| VF8 — Backend nativo y self-hosting formal | VF7; backend propio existente y certificado por su etapa. | Semántica de instrucciones/formato de ejecutable, prueba del backend nativo y evolución hacia bootstrap/self-host de verificador/documentación. | Preservación hasta instrucciones/bytes bajo un modelo de CPU/OS/ABI; etapas de bootstrap reproducibles y confianza documentada. |

## 3. Reglas de trabajo entre fases

- Cada fase conserva la semántica de Vega; cualquier cambio de diseño debe aprobarse y actualizar la especificación normativa en la misma serie.
- No se implementa la sintaxis de contratos antes de definir su semántica y forma de obligaciones. Una anotación parseada no es una demostración.
- El mismo bundle verificado alimenta los backends. No se agregan AST/IR/lógicas paralelas de conveniencia.
- Cada claim tiene alcance exacto, raíz theorem, perfil y dependencias reproducibles.
- La ausencia de prueba, axioma permitido no declarado, import inconsistente o mismatch de fingerprint no puede dar estado verde.
- IA y automatizadores son generadores de candidatos; el kernel comprueba los términos finales.
- Tests, fuzzing, sanitizers y auditorías diferenciales siguen siendo obligatorios como evidencia empírica, pero no se presentan como teoremas.
- Se conserva el registro de estados de la base de confianza de VERIFICACION_FORMAL.md, incluyendo runtime, biblioteca estándar, asignadores, FFI, toolchains, assembler, linker, CPU y OS.
- Vega Web, Data, RPC, ciencia, tipos numéricos nuevos, concurrencia y self-hosting entran solo mediante la semántica común y sus pruebas, no con verificadores lógicos separados.

## 4. Reporte de estado

En el estado actual de documentación, todos los objetivos de VF1–VF8 permanecen pendientes de implementación. Las verificaciones actuales y el estado de CI se informan en sus términos propios. Cerrar P0 habilita inmediatamente VF1, pero no convierte automáticamente los niveles 1/2/3 de garantía: cada nuevo nivel requiere sus certificados conectados y comprobados.
