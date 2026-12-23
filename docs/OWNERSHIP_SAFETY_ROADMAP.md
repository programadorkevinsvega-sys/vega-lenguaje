# Hoja de ruta de implementación: ownership y préstamos

Este documento complementa `ESPECIFICACION_V0.md`; no cambia la sintaxis ni las decisiones normativas. La especificación normativa prevalece si hay discrepancias. La sección **Auditoría inicial del código** y la secuencia de fases registran el diagnóstico/plan de la fecha en que se redactó este roadmap; no deben leerse como una descripción del estado actual. Para el estado vigente de CFG, préstamos y Drop, consultar [OWNERSHIP_CFG_V0.md](OWNERSHIP_CFG_V0.md), [FASE_1_1_MODELO_COMPLETO_PROPIETARIOS.md](FASE_1_1_MODELO_COMPLETO_PROPIETARIOS.md), [contratos_tipos.md](contratos_tipos.md) y [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md).

## Auditoría inicial del código

Revisión de `src/checker.rs`, `src/typeck.rs`, `src/ast.rs`, `tests/seguridad/README.md` y `tests/seguridad/run-security.sh`.

- El checker actual tiene estados `Live`, `Moved` y `MaybeMoved`, pero el estado de préstamo de una variable es un booleano (`borrowed`). No representa simultáneamente varios préstamos de lectura, exclusividad por clase ni el alcance/último uso.
- El conflicto en llamadas ya distingue algunas rutas de campos y permite campos disjuntos, pero no constituye un sistema general de préstamos que abarque el cuerpo de la función.
- El análisis de bucles usa dos pasadas fijas. La especificación exige un análisis de punto fijo hasta estabilizar el estado.
- `TypeFacts` ofrece `Copy`, `Owned` y `Unknown`. El checker conserva heurísticas para llamadas/métodos sin firma; el desconocimiento no puede transformarse en una garantía positiva de seguridad.
- La especificación prohíbe almacenar vistas en structs, capturarlas en async/hilos y retornarlas salvo `from`; el checker actual declara que no cubre `slice`/ `from`.
- La suite actual deja explícitamente pendientes préstamos que escapan, aliasing entre ramas/llamadas indirectas, y seguridad concurrente end-to-end de Vega. TSan C independiente no demuestra seguridad de programas Vega.

## Secuencia obligatoria

### 1. Modelo de préstamos basado en lugares
- Introducir una representación de lugar/proyección: binding raíz, campos y accesos indexados.
- Registrar préstamos compartidos y mutables con origen, lugar prestado y ámbito.
- Permitir préstamos compartidos simultáneos y campos disjuntos.
- Rechazar préstamos mutables solapados, mezcla de lectura/escritura incompatible y accesos a través de alias desconocidos.
- No cambiar la sintaxis visible del lenguaje.

### 2. Análisis de vida de vistas
- Identificar vistas `str` y `Slice[T]` en el análisis de tipos/ownership.
- Calcular último uso por flujo; mantener el origen congelado hasta ese punto.
- Rechazar almacenamiento en tipos propietarios, retorno sin `from`, captura async y transferencia a hilos.
- Validar que `from` nombra un parámetro compatible y que el valor retornado realmente deriva de ese parámetro.

### 3. CFG y estados de movimiento/préstamo
- Construir o recorrer una representación de flujo que modele ramas, match, bucles y salidas tempranas.
- Calcular un punto fijo para bucles.
- Unir conservadoramente estados de inicialización y préstamos en cada merge.
- Preservar el comportamiento de reasignación de variables `var` después de un movimiento.

### 4. Propiedad parcial y tipos compuestos
- Definir movimientos de campos y estado parcial de structs/enums.
- No permitir extraer campos de valores prestados.
- Verificar movimientos a través de Option/Result, patrones, colecciones, retornos y métodos.
- Revisar contratos de llamadas indirectas y funciones/módulos opacos.

### 5. Backend C y runtime
- Auditar caminos de éxito, error, `?`, retornos tempranos y destrucción.
- Garantizar liberación exactamente una vez y no usar memoria después de liberar.
- Añadir pruebas ASan/UBSan que ejecuten los caminos Vega generados.
- El sanitizer es complemento dinámico; no sustituye las reglas estáticas.

### 6. Concurrencia
- No habilitar concurrencia segura hasta implementar `Send`, `Shared`, `Weak` y sincronización.
- Probar programas escritos en Vega y su C generado bajo TSan.
- Mantener explícito que las pruebas TSan C actuales solo verifican el detector.

## Contrato de cada fase

Cada fase debe:
1. Actualizar pruebas positivas y negativas Vega.
2. Incluir regresiones para casos ya aceptados.
3. Mantener todos los tests anteriores; no borrar ni omitir fixtures.
4. Ejecutarse en el job obligatorio `quality`.
5. Actualizar `ESPECIFICACION_V0.md` solo si se aprueba un cambio de diseño; una implementación que completa el diseño no debe cambiar la sintaxis.
6. Documentar las limitaciones que sigan pendientes.

No declarar seguridad equivalente a Rust hasta que todas las garantías relevantes estén implementadas y probadas de extremo a extremo.
