#ifndef VEGA_FFI_H
#define VEGA_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

#define VEGA_FFI_ABI_VERSION 2

/* Tipos base compartidos entre el C generado por Vega y el adaptador nativo.
 * lg_str conserva su indicador heap para valores propietarios/retornos.
 * Los parámetros externos read String usan lg_str_view, que no tiene heap. */
typedef struct lg_str {
    const char *ptr;
    int64_t len;
    uint8_t heap;
} lg_str;

/* Préstamo read String: vista por valor que no expone ownership ni destructor. */
typedef struct lg_str_view {
    const char *ptr;
    int64_t len;
} lg_str_view;

typedef uint8_t lg_unit;

typedef struct lg_Error {
    lg_str msg;
} lg_Error;

/* Úselas solo para consumir parámetros propietarios own String/Error desde C.
 * Un parámetro read String llega como lg_str_view y nunca se libera. */
static inline void vega_drop_string(lg_str *value) {
    if (value == NULL) return;
    if (value->heap != 0) free((void *)value->ptr);
    *value = (lg_str){0};
}

static inline void vega_drop_error(lg_Error *value) {
    if (value != NULL) vega_drop_string(&value->msg);
}

/* Declare la representación del wrapper de un tipo opaco de Vega:
 *   extern store:
 *       type Buffer
 * Produce el mismo tag y typedef que genera el backend: lg_store_Buffer. */
#define VEGA_DECLARE_OPAQUE(module, type) \
    typedef struct lg_##module##_##type { void *ptr; } lg_##module##_##type

/* Construya textos cuyo almacenamiento será liberado por Vega cuando heap=1.
 * El adaptador transfiere la propiedad del buffer junto con el descriptor. */
#define VEGA_OWNED_STRING(buffer, length) \
    ((lg_str){ .ptr = (buffer), .len = (int64_t)(length), .heap = 1 })

/* Los símbolos ABI emitidos por Vega siguen estos patrones:
 *   función libre: vega_<module>_<function>
 *   método:        vega_<module>_<Type>_<method>
 *   destructor:    vega_<module>_<Type>_drop
 */

#endif /* VEGA_FFI_H */
