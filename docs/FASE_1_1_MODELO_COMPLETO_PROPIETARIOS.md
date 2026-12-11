# Fase 1.1 — Modelo completo de propietarios

**Estado oficial:** `EN IMPLEMENTACIÓN`  
**Rama de trabajo:** `feature/phase-1-1-owner-model-completion`  
**Base:** `main` actualizado después de integrar el PR #9.  
**Alcance:** exclusivamente Fase 1.1 del roadmap maestro Resource SSA.

Esta fase no se considera completa por tener tipos, estructuras o pruebas unitarias aisladas. Debe existir un modelo coherente de identidad, adquisición, transferencia, reemplazo y estado de cada propietario, conectado al pipeline real del compilador y verificado antes de generar código.

## 1. Objetivo y regla fundamental

Toda asignación de un valor propietario debe dejar explícito:

1. Qué identidad de propietario representa el recurso.
2. Qué operación crea, adquiere o transfiere esa propiedad.
3. Qué ubicación/valor SSA pasa a ser su titular.
4. Qué sucede con el propietario anterior del destino.
5. Qué ocurre con los propietarios anidados (campos/payloads).
6. Qué estado queda en origen y destino en cada camino del CFG.

Si cualquiera de estos puntos no puede demostrarse, el programa debe rechazarse antes de codegen. No se permite resolver ambigüedades suponiendo que el recurso sigue vivo, copiando identidades ni omitiendo destrucciones.

**Punto activo:** 1 — Identidad única de propietarios. El punto 2 y todos los posteriores permanecen bloqueados hasta que el punto 1 esté `COMPLETA` y certificado.

## 2. Checklist de implementación y certificación

### Identidad y alcance

- [ ] Definir identidad única de cada propietario, independiente de `LocalId`.
- [ ] Representar propietarios temporales y permanentes.
- [ ] Asociar cada valor SSA con su propietario.
- [ ] Garantizar unicidad determinista y detectar colisiones/duplicados, incluidos propietarios Phi.
- [ ] Separar identidad lógica, ubicación, valor SSA y asignación física; no reutilizar un ID de una categoría como si fuera otra.

### Adquisición y transferencia

- [ ] Representar asignaciones entre locales.
- [ ] Representar transferencias entre funciones.
- [ ] Representar transferencia mediante parámetros `own`.
- [ ] Representar retornos de propietarios y adquisición del resultado en el llamador.
- [ ] Representar reemplazos de valores que ya tienen propietario.
- [ ] Definir explícitamente el destino y el destino anterior de cada reemplazo.
- [ ] Rechazar transferencias a llamadas sin contrato verificable.

### Agregados y tipos algebraicos

- [ ] Representar propietarios almacenados en campos y estructuras.
- [ ] Preservar identidades de propietarios anidados al mover/reubicar un agregado.
- [ ] Representar propietarios dentro de `Option`, `Result`, enums y tipos genéricos.
- [ ] Tratar payloads, variantes, campos parcialmente movidos y re inicialización sin duplicar ni perder propietarios.

### Estados y transiciones

- [ ] Definir y validar estados: no inicializado, válido, movido, parcialmente movido, prestado y destruido.
- [ ] Definir estados adicionales de tránsito/retorno solo con transiciones y terminales explícitos.
- [ ] Rechazar estados ambiguos o transferencias no demostrables.
- [ ] Verificar uniones de ramas y convergencias de bucles sin convertir estados inciertos en válidos.
- [ ] Exigir que toda salida de función tenga cada propietario transferido, retornado o destruido; no puede quedar propiedad viva o en tránsito sin destino.

## 3. Hallazgos de auditoría inicial

La rama integrada por el PR #8 ya contiene `src/owner_model.rs`, con `OwnerId`, `OwnerDefinition`, `OwnerOrigin`, `OwnerLocation`, `OwnerState`, acciones de transferencia/reemplazo, ubicaciones proyectadas, `lower()`, `verify_function_model()`, `verify_module()` y pruebas unitarias.

La auditoría de esa implementación identificó estas deudas que este PR debe cerrar:

1. **Integración obligatoria:** conectar `owner_model::lower()` y `owner_model::verify()` al pipeline real de frontend/Resource SSA/verified IR. La presencia del módulo y sus pruebas no prueba que todos los programas pasen por él. El codegen debe quedar bloqueado ante error.
2. **Identidad Phi:** reemplazar la dependencia de un hash de 32 bits como garantía de unicidad por un esquema determinista con registro/validación de identidades y colisiones.
3. **Transferencia interprocedimental:** comprobar llamador → parámetro `own` del callee y retorno callee → resultado del caller, incluyendo identidad, tipo, estado y transferencia única.
4. **Reemplazos:** modelar explícitamente la destrucción del propietario anterior antes de instalar el nuevo; validar alias/propietario idéntico, fallos y caminos de control.
5. **Agregados:** completar movimientos/re inicialización de campos, structs, enums y payloads anidados de `Option`/`Result`/genéricos.
6. **Estados y CFG:** demostrar transiciones válidas en ramas, retornos, propagación de error y bucles; los joins ambiguos deben fallar de forma conservadora.
7. **Cobertura de pruebas:** las pruebas unitarias actuales son una base, no certifican por sí solas todos los requisitos ni la conexión con el pipeline.

Estos hallazgos son una lista de trabajo, no una afirmación de que cada comportamiento esté completamente ausente. Cada punto debe revisarse contra el código actualizado antes de cambiarlo para evitar duplicar implementaciones ya válidas.

## 4. Integración obligatoria

- [ ] Auditar el camino real desde AST/frontend hasta Resource SSA y verified IR.
- [ ] Ejecutar el lowering del modelo de propietarios para todas las funciones admitidas.
- [ ] Ejecutar el verificador de propietarios en el pipeline obligatorio, no solo desde tests o herramientas auxiliares.
- [ ] Hacer que cualquier error de lowering/verificación impida generar C y ASM.
- [ ] Preservar IDs y contratos de propietarios en las conversiones entre IR; no reconstruir ownership por separado en cada backend.
- [ ] Verificar que las llamadas internas y externas tengan contratos explícitos; rechazar contratos desconocidos.
- [ ] Mantener una sola autoridad semántica para C y ASM: el frontend/IR verificada.

### Ruta de integración auditada para el punto 1

El camino de producción comprobado es:

`main` → `ir_lowering::lower` → `verified_ir::verify` → `verify_frontend_module` → `resource_ir::lower_and_verify` → `owner_model::lower_function_for_resource` → `owner_model::verify_module`.

La verificación Resource SSA forma parte de `verified_ir::verify`, que se ejecuta antes de las rutas de emisión C y ASM. Un error en el modelo de propietarios se propaga como diagnóstico de IR no verificada y bloquea la generación.

El punto 1 está en implementación: `OwnerId` tiene un espacio lógico separado por función y clase; los índices SSA se asignan independientemente de `ValueId`; `OwnerValueBinding` asocia cada expresión propietaria con un `OwnerId` directo o con la ubicación cuya identidad resuelve el CFG; Phi y proyecciones usan un registro tipado con asignación monotónica y fallo ante agotamiento. `AllocationId` y los IDs dinámicos de elementos permanecen en sus dominios de Resource SSA, separados de `OwnerId`.

Esta descripción registra la integración existente, no certifica el cierre. Los checkboxes del punto 1 permanecen abiertos hasta que todas sus pruebas y el gate `quality` pasen sobre el commit final.

## 5. Pruebas obligatorias

### Positivas

- [ ] Crear propietario temporal y permanente.
- [ ] Asignar/mover entre locales y reutilizar un local después de re inicializarlo.
- [ ] Transferir un recurso a parámetro `own` y verificar adquisición en el callee.
- [ ] Retornar un recurso y verificar adquisición por el caller.
- [ ] Reemplazar un valor propietario y verificar destrucción única del anterior.
- [ ] Mover structs completos y campos individuales; re inicializar campos movidos.
- [ ] Mover y extraer payloads propietarios de `Option`, `Result` y enums.
- [ ] Cubrir tipos genéricos concretos y valores anidados.
- [ ] Cubrir ramas, joins, bucles y retornos normales/de error.

### Negativas

- [ ] Leer, mover o destruir un propietario ya movido/destruido.
- [ ] Doble transferencia, doble adquisición o doble destrucción.
- [ ] Sobrescribir un destino propietario sin resolver primero el propietario anterior.
- [ ] Retornar o pasar a `own` sin transferir exactamente una vez.
- [ ] Transferir a función/parámetro incompatible o sin contrato.
- [ ] Crear identidad duplicada o colisión Phi.
- [ ] Acceder a campo/payload no inicializado o ya movido.
- [ ] Dejar propietarios vivos/en tránsito sin destino al salir de una función.
- [ ] Unir ramas con estados incompatibles y aceptar un estado no demostrable.
- [ ] Cubrir caminos de error y retornos tempranos.

### Propiedades de aceptación

- [ ] Cada definición propietaria tiene identidad única y tipo compatible.
- [ ] Cada valor SSA propietario se relaciona con una identidad explícita.
- [ ] Cada adquisición, transferencia, reemplazo, retorno o destrucción tiene una transición verificable.
- [ ] Cada ubicación tiene como máximo un propietario activo.
- [ ] Una identidad no puede estar simultáneamente en dos ubicaciones propietarias.
- [ ] Los propietarios anidados se transfieren/reubican junto con su agregado, sin duplicación.
- [ ] Ningún camino termina con propietario vivo o en tránsito sin resolución.
- [ ] El compilador rechaza todo caso ambiguo antes de codegen.
- [ ] Las pruebas verifican el comportamiento del pipeline real, no solo helpers internos.

## 6. Fuera de alcance de este PR

Este PR no debe absorber la implementación completa de las fases 1.2–1.7, el runtime físico del Bloque 2, la migración integral del backend C del Bloque 3, la expansión del backend ASM del Bloque 4 ni la certificación global del Bloque 5. Puede añadir los contratos mínimos necesarios para que el modelo de propietarios sea verificable e integrado, pero no debe declarar completadas esas fases.

No incluir cambios del reducer estructural ni del oráculo generativo del PR #9 salvo que una prueba de Fase 1.1 necesite una integración mínima claramente justificada. No modificar ni fusionar el PR #9 desde este PR.

## 7. Reglas de trabajo y CI

- Mantener el gate obligatorio `quality`; nunca quitar, saltar o debilitar pruebas para conseguir un CI verde.
- Si falla cualquier job, corregir la causa y volver a ejecutar CI antes de continuar.
- Ejecutar formato, build, Clippy, pruebas unitarias e integración afectadas.
- Añadir pruebas positivas y negativas por cada cambio semántico.
- Preferir archivos de código de hasta 200 líneas cuando sea razonable; dividir módulos por responsabilidad sin crear stubs.
- Documentar límites reales; no presentar instrumentación o pruebas aisladas como garantía de runtime.
- No habilitar comportamiento inseguro ni inferir propiedad cuando falten pruebas.
- No fusionar este PR ni modificar `main` sin autorización expresa.

## 8. Criterio para cerrar la Fase 1.1

La fase solo cambia a **`COMPLETA`** cuando todos los checkboxes obligatorios de esta especificación estén satisfechos, el modelo esté conectado al pipeline obligatorio, los casos positivos y negativos pasen, el codegen quede bloqueado ante estados ambiguos y el CI `quality` esté verde sobre el commit final.

Hasta entonces, el estado oficial permanece **`IMPLEMENTADA_NO_CERTIFICADA`**. No se permite avanzar declarando esta fase cerrada por tener únicamente la estructura del modelo o sus pruebas unitarias.


## 9. Regla de cierre secuencial y prohibición de integración parcial

Esta regla es obligatoria para todo el trabajo de este PR y prevalece sobre cualquier planificación que sugiera avanzar por conveniencia.

- **No se comienza el punto siguiente** hasta que el punto actual esté implementado al 100 %, integrado en el pipeline de producción, verificado y certificado con pruebas positivas y negativas.
- Queda **totalmente prohibido** dejar un punto con implementación parcial, integración parcial, código desconectado, rutas alternativas que omitan el contrato, validación solo en tests, instrumentación que no gobierne la compilación real o stubs presentados como funcionalidad.
- Un tipo, estructura, helper, API o prueba aislada no cuenta como implementación terminada. La funcionalidad debe ser consumida obligatoriamente por el camino real de compilación y debe bloquear la generación de código cuando falle.
- No se permite marcar un subpunto como cerrado si su contrato no está conectado de extremo a extremo a todos los consumidores de producción que le correspondan.
- Cada punto debe incluir: auditoría del estado existente; implementación completa; integración obligatoria; pruebas positivas; pruebas negativas; pruebas de regresión; ejecución del gate `quality`; revisión de los cambios y evidencia del resultado.
- Si aparece una deuda, ambigüedad o dependencia no resuelta dentro del punto activo, el trabajo se detiene en ese punto. Se corrige ahí; no se desplaza la deuda al punto siguiente ni se documenta como “pendiente para después” para aparentar cierre.
- Si CI falla, no se avanza. Se corrige la causa y se vuelve a ejecutar el gate completo.
- El estado `COMPLETA` solo se asigna al punto cuando toda su funcionalidad real está conectada y las pruebas demuestran tanto aceptación válida como rechazo de los casos inválidos.

### Orden obligatorio de ejecución

1. **Punto 1 — Identidad única de propietarios:** identidad sin colisiones e independiente de `LocalId`; propietarios temporales y permanentes; asociación explícita con valores SSA; identidad Phi determinista y sin hashes como garantía de unicidad; separación de identidad lógica, ubicación, valor SSA y asignación física; registro y verificación globales; integración obligatoria en el pipeline antes de codegen. No iniciar el punto 2 hasta cerrar y certificar todo lo anterior.
2. Punto 2 — Adquisición y transferencia. Bloqueado hasta que el punto 1 esté `COMPLETA`.

El mismo criterio de bloqueo secuencial se aplica a todos los puntos restantes de la sección 2: se ejecutan en orden y ninguno puede quedar parcialmente implementado o conectado.
