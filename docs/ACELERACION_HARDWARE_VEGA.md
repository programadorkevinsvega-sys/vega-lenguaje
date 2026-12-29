# Aceleración por hardware en Vega

> **Dirección aprobada; no implica soporte actual.** SIMD, CPU multinúcleo, GPU y aceleradores son implementaciones de operaciones de una semántica común, no nuevos dialectos.

## Representación y targets

Las operaciones acelerables deben derivarse de Verified IR/Resource SSA y conservar tipos, efectos, límites, layouts, ownership y contratos. Una optimización puede usar una representación interna de selección, pero debe estar conectada a la IR canónica por una transformación verificable; no se acepta una IR semántica desconectada.

El target de compilación y sus capacidades se informan explícitamente. La arquitectura no fija SSE/AVX ni una marca como semántica. El backend selecciona instrucciones compatibles con el perfil; dispatch multiversión y fallback solo son válidos si cada ruta implementa la misma operación definida y sus precondiciones verificadas. Una operación no soportada debe rechazarse antes de emitir código.

## SIMD y reglas numéricas

La vectorización futura cubre operaciones por lanes, loops, reducción, matrices/tensores y procesamiento de datos solo cuando sus tipos, shapes, overflow, layout y aliasing estén representados. IEEE-754 exige fijar NaN, infinito, subnormales, redondeo, excepciones y orden de evaluación. Cambiar el orden de una reducción puede cambiar el resultado; no se autoriza por “optimización” implícita. `fast-math` y contratos relajados requerirían decisión de diseño explícita y modo identificable, con garantías distintas documentadas.

Una transformación de vectorización, loop, simplificación o reordenamiento tendrá precondiciones, postcondiciones, invariantes, relación de simulación/equivalencia y pruebas negativas. Benchmarks no demuestran preservación.

## GPU y aceleradores

La arquitectura debe poder acomodar perfiles de distintos fabricantes y APIs multiplataforma. SYCL/OpenCL, CUDA y HIP son candidatos de investigación para evaluar cuando la fase correspondiente inicie; su mención no selecciona proveedor ni declara compatibilidad. Sus modelos difieren en memoria, ejecución, compilación y herramientas. La selección se justificará con targets soportados, especificaciones versionadas, licencias, disponibilidad y una prueba vertical acotada.

El modelo tipado debe distinguir memoria host/device y operaciones explícitas de asignación, transferencia, préstamo/vista, sincronización, shape/strides/layout, límites, error de dispositivo, cancelación y destrucción. Un buffer de dispositivo no se usa como objeto ordinario de CPU ni se convierte en puntero genérico para evitar checks. Fallo de alloc/copia/launch deja un estado de recursos válido. Kernel arguments tienen contratos de acceso y lifetimes; los aliases que no se puedan probar se rechazan.

Matrices, `Tensor`, `NDArray`, tipos de precisión y autodiferenciación dependen del roadmap de tipos y no se vuelven implementados por esta arquitectura. Shape, strides, broadcasting y sparsity requieren contratos independientes en [INVENTARIO_TIPOS.md](INVENTARIO_TIPOS.md).

## Consistencia de memoria y ejecución de dispositivos

El modelo host/device será explícito. La memoria host y device se considera separada y no coherente por defecto; cualquier perfil de hardware que ofrezca coherencia debe declararla y probar sus condiciones. Las transferencias son operaciones visibles con ownership, buffers, offsets, tamaños, errores y lifetimes explícitos. Un puntero host no se convierte implícitamente en puntero device.

Cada cola/stream declarará el orden garantizado dentro de ella. No se presume orden entre colas/streams independientes: la dependencia requiere evento, espera u operación de sincronización definida por el perfil. La finalización del kernel y la visibilidad de escrituras host/device son eventos distintos y explícitos.

Los atomics device exponen únicamente órdenes y scopes que el target soporte y cuya correspondencia semántica esté documentada. No se supone que un atomic host sea automáticamente interoperable con un atomic device. Fallos de enqueue, launch, transferencia o sincronización deben dejar los buffers en estados de ownership/Drop válidos.

### Modelo de fallos de dispositivo

El contrato de dispositivo debe distinguir al menos: fallo de asignación, transferencia parcial/fallida, error de enqueue/launch, excepción o fault del kernel cuando el runtime la exponga, timeout, cancelación, pérdida/reset del dispositivo y fallo de sincronización. Debe definir qué operaciones pueden haber producido efectos antes del error, cómo se informa el error y cómo se recuperan o destruyen buffers y eventos sin doble liberación ni uso posterior. Si un target no permite conocer el estado de finalización de manera suficiente, Vega no promete rollback ni ejecución atómica; el resultado se expone como estado indeterminado solo si la semántica lo permite, o se rechaza el perfil.

### Lanes, alineamiento y límites

Las operaciones vectoriales declaran ancho de vector, alineamiento requerido, tamaño lógico, máscara de lanes activas y semántica de tail. Un load/store no puede leer ni escribir fuera del buffer para completar un vector. El backend debe usar máscaras seguras, un tail escalar probado o rechazar la operación si no existe lowering correcto. El alineamiento no se infiere del allocator sin evidencia; el acceso no alineado solo se usa cuando la ISA y el contrato lo permitan.

Las reducciones y reordenamientos numéricos conservan el orden y la precisión que establezca el tipo. Un cambio por paralelismo, FMA o modo de redondeo requiere regla explícita y perfil de garantía distinto; no se activa como optimización transparente.

## Pruebas y certificación

Cada target declara compiler/runtime/driver/ABI y subset. La aceptación incluye pruebas positivas/negativas de límites y memoria, errores de asignación/dispositivo, transferencias y Drop, comparación secuencial/paralela donde el contrato lo permita, resultados numéricos dentro de la regla formal exacta, y tests con el toolchain real. Transformaciones cubiertas como formales requieren certificado VFV; de lo contrario quedan etiquetadas como empíricamente validadas o confiadas según el [registro de confianza](VEGA_TRUST_CHAIN.md).

## Estado

No se declara hoy backend GPU, tensor ejecutable universal, SIMD de Vega ni paralelismo de producción por esta documentación. C/ASM mantienen sus perfiles y límites de [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md). La investigación de tecnologías se hará al iniciar fases del [roadmap](ROADMAP_AI_PARALLEL_BOOTSTRAP.md), no se introduce código en P0.

Para la evaluación técnica de candidatos se consultarán especificaciones primarias versionadas, como [Khronos SYCL](https://github.com/KhronosGroup/SYCL-Docs), y documentación de cada API/toolchain que se considere. La referencia no selecciona SYCL ni añade dependencia.
