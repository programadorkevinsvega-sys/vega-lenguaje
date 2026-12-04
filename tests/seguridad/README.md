# Suite obligatoria de seguridad de Vega

Esta suite se ejecuta en CI. Cualquier caso que falle bloquea el job `quality`.
No se permite borrar, omitir o debilitar un caso para conseguir un CI verde.

## Cobertura ejecutada en cada CI

- Rust: `cargo check --all-targets`, `cargo test --all-targets` y Clippy con `-D warnings`.
- Ownership/préstamos: fixtures positivos de lectura, movimiento parcial/reinicialización y contratos externos `read`/`mut`/`own`; negativos de mover un préstamo, extraer campos de structs prestados, uso después de mover, reasignación inmutable, aliasing mutable, llamadas externas sin firma y transferencias desde préstamos.
- Option: `Some`, `None`, `get` presente/ausente, `unwrap` válido e inválido y propagación `?`.
- Result: `Ok`, `Err`, conversión de texto válida/inválida, `unwrap` válido e inválido y propagación `?`.
- Colecciones: índices inicial/final, índice negativo y fuera de longitud con `get`, claves existentes/ausentes, accesos directos inválidos de List y Map.
- Estrés: 50.000 elementos en List, 20.000 entradas en Map, crecimiento, lookup, limpieza y monomorfización genérica con más de un tipo.
- Runtime, C generado y FFI: compilación/ejecución con AddressSanitizer y UndefinedBehaviorSanitizer; el adaptador FFI verifica ABI, lectura, mutación prestada, transferencia `own`, destructor de handles y liberación de cadenas en registros retornados.
- ThreadSanitizer: prueba concurrente C sincronizada para verificar que el runner de CI dispone de TSan y que no reporta races en ese escenario.

## Contrato de los fixtures

- Cada archivo en `positivos/` debe compilar y ejecutarse sin errores ASan/UBSan.
- Cada archivo en `negativos/` debe ser rechazado por Vega.
- Cada programa de `runtime/` debe fallar exactamente con un panic controlado y el mensaje esperado. Un fallo de ASan, UBSan, señal o segmentation fault **no cuenta como comportamiento correcto**.
- Cada nuevo ejemplo o tipo público debe ampliar las pruebas de seguridad correspondientes.
- Los casos deben probar tanto operaciones de lectura como escritura cuando la API las ofrece.

## Garantías que todavía no se pueden declarar completas

La suite detecta regresiones, pero no es una prueba formal de seguridad. Las limitaciones actuales del lenguaje/runtime deben permanecer visibles:

1. **Préstamos y referencias:** el checker cubre movimiento completo y parcial por campo, reinicialización de campos, uso después de mover, mutabilidad, aliasing en una misma llamada y rechazo de llamadas opacas sin contrato. No implementa todavía un análisis completo de lifetime, préstamos que escapan, aliasing a través de llamadas indirectas ni una regla general equivalente al borrow checker de Rust. Los tests actuales no prueban esas propiedades completas.
2. **Concurrencia Vega:** el runtime de red es actualmente bloqueante y monohilo. `concurrencia/tsan.c` es una prueba del toolchain y del runtime C sincronizado; no acredita que Vega pueda compartir valores entre hilos sin races. Antes de incorporar hilos se requieren semántica formal de `Send`/compartición, fixtures Vega positivos/negativos y ejecución de todos ellos bajo TSan.
3. **Colecciones:** los tests verifican los límites expuestos por la API actual. Cada nueva operación, tipo de elemento y camino de crecimiento/eliminación debe añadir casos equivalentes.
4. **C generado/runtime:** ASan/UBSan solo observan los caminos ejecutados. No garantizan ausencia universal de comportamiento indefinido ni sustituyen el análisis estático.
5. **FFI y funciones externas:** el backend prueba ABI C v2 síncrono con prototipos generados, `lg_str_view` no propietaria para `read String`, cabecera derivada del programa, símbolos deterministas, wrappers opacos, transferencia `own` y destructores. La declaración sigue siendo una frontera de confianza: el compilador verifica al llamador, pero no puede demostrar que la biblioteca binaria obedezca el contrato ni que no retenga una vista. Los parámetros `read String` usan `lg_str_view` sin `heap`, probado con literales y variables bajo ASan/UBSan. Los préstamos `read`/`mut` de registros con recursos embebidos y `mut String` se rechazan en typeck y codegen mientras no exista una vista ABI recursiva segura; los parámetros genéricos se validan al especializar su tipo concreto. Los contratos externos `async`, futures/await, métodos externos genéricos y callbacks C aún no tienen codegen; por ello `ejemplos/api.lang` sigue validándose en frontend y no se compila como binario. Ver [REGLAS_FFI_C.md](../../docs/REGLAS_FFI_C.md) y [FFI_C_ABI.md](../../docs/FFI_C_ABI.md).

## Regla de integración

El workflow `.github/workflows/ci.yml` ejecuta la suite en cada push a `main` y pull request hacia `main`. Para impedir realmente la integración de PRs sin CI verde, el administrador debe marcar el job **`quality`** como verificación requerida en las reglas de protección de `main`, impedir bypass y restringir quién puede modificar esas reglas.

No se debe presentar la seguridad de referencias/préstamos ni la concurrencia como equivalente a Rust hasta implementar y probar las garantías pendientes.
