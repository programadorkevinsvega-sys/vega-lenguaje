# Computación paralela de Vega

> **Decisión arquitectónica aprobada; no implementada como modelo general.** Ningún hilo, task o acelerador puede habilitar acceso que el modelo común de tipos, ownership, préstamos y CFG rechace.

## Semántica antes que API

La semántica normativa vigente sigue en [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md), en particular su sección de concurrencia. Este documento no agrega sintaxis, traits ni operaciones fuente. Antes de habilitarlos se formalizarán estados, transiciones, observables, sincronización, cancelación, errores y terminación en [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md).

La concurrencia se representa progresivamente en Verified IR/Resource SSA: CFG y efectos explícitos, identidades `ValueId`, `OwnerId`, `AllocationId`, `LoanId`, y contratos de transferencia/sincronización. Una cola runtime o hilo nativo no sustituye esos hechos ni crea un ownership paralelo.

## Reglas objetivo

- Mover un recurso a una tarea transfiere un único dueño; el origen deja de ser utilizable.
- Compartir requiere una forma explícita y un contrato de sincronización. `Shared[T]`, `Weak[T]` y `Mutex[T]` conservan los límites ya aprobados; no implican `Arc`, locks implícitos ni alias mutables permitidos.
- Un préstamo solo cruza una frontera de tarea/hilo si su vida, retención, aliasing y sincronización están representados y comprobados. Si el checker no puede demostrarlo, rechaza.
- Mutación concurrente exige exclusividad o sincronización formalmente definida. El runtime no subsana una carrera aceptada incorrectamente por el frontend.
- Tasks deben definir join, propagación de error, cancelación, limpieza, Drop, panic/unwind y efectos de terminación. Los casos no formalizados siguen rechazados.
- El scheduler puede elegir un orden de intercalado. El contrato especificará si cada operación exige determinismo, orden parcial o permite resultados dependientes del orden; no se afirmará equivalencia secuencial si la especificación no la garantiza.

## Modelo de memoria y orden de ejecución

Antes de introducir sintaxis o runtime, la semántica formal debe definir una relación de orden parcial `happens-before` sobre eventos concurrentes. La especificación debe distinguir:

- `sequenced-before`: orden dentro de una tarea/hilo.
- `synchronizes-with`: relación inducida por operaciones de sincronización cuya semántica esté definida.
- `happens-before`: cierre transitivo de las relaciones anteriores.
- Conflicto: accesos concurrentes al mismo lugar, al menos uno mutable y no atómico.

En código Vega seguro, los conflictos de datos no ordenados deben rechazarse o quedar excluidos por una demostración de partición/exclusividad; no se convierten en comportamiento indefinido que el usuario deba tolerar. Una frontera FFI queda cubierta solo por el contrato y las hipótesis externas declaradas.

La semántica definirá visibilidad de escrituras y lectura de valores a partir de `happens-before`, además de inicialización y publicación de recursos. No se infiere visibilidad por el orden accidental del scheduler ni por el comportamiento habitual del hardware.

### Atomics y órdenes de memoria

La especificación futura debe definir operaciones atómicas por tipo/target y el significado de los órdenes de memoria. Debe contemplar, si se habilitan, `relaxed`, `acquire`, `release`, `acq_rel` y `seq_cst`, con las restricciones aplicables y una relación total compatible para `seq_cst`. Estos nombres no constituyen una API aprobada ni están disponibles actualmente. La primera implementación se limita a un subconjunto explícito y verificable; no se aceptan órdenes que target/runtime no pueda implementar fielmente.

### Barreras y fases de sincronización

Una barrera debe declarar el conjunto/contador de participantes, su generación/fase, la condición de liberación y el comportamiento cuando una tarea falla, se cancela o nunca llega. La regla de visibilidad debe especificar qué escrituras previas a la barrera quedan visibles después de ella, a qué participantes y bajo qué memoria. No se admite un barrier que pueda quedar bloqueado indefinidamente sin que ese resultado forme parte explícita del contrato. Canales, eventos, join y locks tendrán igualmente reglas de orden/visibilidad concretas.

### Seguridad frente a progreso

La ausencia de data races no demuestra ausencia de deadlocks, livelocks o starvation. Son propiedades de progreso separadas. Vega no promete fairness del scheduler, lock-freedom, wait-freedom ni terminación de tareas salvo que el contrato y la evidencia de runtime/target lo sustenten. Las garantías de join, cancelación, panic/unwind, propagación de errores y Drop deben definirse antes de habilitar la API correspondiente.

## Extensiones que requieren decisión semántica

Un futuro API puede considerar threads, tasks, pools, work stealing, canales tipados, Mutex, sincronización, reducción y cancelación. Nombres, firmas y sintaxis no están aprobados por este catálogo. Cada primitiva necesita contratos de memoria, ownership, error, fairness/terminación cuando se reclame y destrucción.

La primera etapa paralela debe acotar un modelo determinista y verificable (por ejemplo, particiones disjuntas con propiedad transferida) antes de habilitar concurrencia general. Cualquier clasificación de `Send` o requisito equivalente tendrá semántica Vega explícita y no se infiere solo de una implementación de Rust.

## Obligaciones de verificación y pruebas

Las obligaciones progresivas incluyen ausencia de data races y aliasing mutable incompatible, validez de transferencias, sincronización, inicialización, uso-after-free, doble liberación y Drop exactamente una vez, así como cancelación/error coherentes. Tests, sanitizers y ejecución diferencial son evidencia empírica; el estatus formal requiere certificados aceptados por VFV.

Antes de habilitar un backend/runtime: pruebas positivas y negativas de propiedad entre tareas, ramas, bucles y cancelación; instrumentación de recursos; ejecución en targets declarados; y prueba de preservación semántica de transformación según [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md). Los benchmarks miden coste, no corrección.

## Estado

La especificación v0 ya exige que las abstracciones concurrentes mantengan transferencia segura, exclusividad y ausencia de data races; esto no significa que exista API general de concurrencia. [IR_VEGA_V0.md](IR_VEGA_V0.md) lista efectos/concurrencia entre extensiones pendientes. Los tipos y su estado se consultan en [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md); la aceleración física está separada en [ACELERACION_HARDWARE_VEGA.md](ACELERACION_HARDWARE_VEGA.md). Fases y gates: [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md).
