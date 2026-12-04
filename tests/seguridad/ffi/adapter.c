#include "ffi.h"

#include <stdlib.h>
#include <string.h>

typedef struct {
    int64_t value;
} native_buffer;

static int64_t released_buffers = 0;

void vega_store_Buffer_drop(void *raw) {
    if (raw != NULL) {
        free(raw);
        released_buffers += 1;
    }
}

lg_store_Buffer vega_store_create(int64_t value) {
    native_buffer *raw = (native_buffer *)malloc(sizeof(*raw));
    if (raw == NULL) abort();
    raw->value = value;
    return (lg_store_Buffer){ .ptr = raw };
}

int64_t vega_store_Buffer_read(const lg_store_Buffer self) {
    const native_buffer *raw = (const native_buffer *)self.ptr;
    return raw == NULL ? -1 : raw->value;
}

lg_unit vega_store_Buffer_bump(lg_store_Buffer *self, int64_t by) {
    native_buffer *raw = (native_buffer *)self->ptr;
    if (raw != NULL) raw->value += by;
    return 0;
}

lg_unit vega_store_Buffer_dispose(lg_store_Buffer self) {
    vega_store_Buffer_drop(self.ptr);
    return 0;
}

int64_t vega_store_identity__Int(const int64_t value) {
    return value;
}

lg_unit vega_store_consume(lg_store_Buffer value) {
    vega_store_Buffer_drop(value.ptr);
    return 0;
}

int64_t vega_store_drop_count(void) {
    return released_buffers;
}

lg_store_Row vega_store_row(void) {
    static const char name[] = "row-from-ffi";
    size_t len = sizeof(name) - 1;
    char *owned = (char *)malloc(len + 1);
    if (owned == NULL) abort();
    memcpy(owned, name, len + 1);
    return (lg_store_Row){
        .f_id = 42,
        .f_name = (lg_str){ .ptr = owned, .len = (int64_t)len, .heap = 1 }
    };
}

/* El prototipo generado recibe solo ptr + len: no existe campo heap que C
 * pueda liberar o confundir con una transferencia de propiedad. */
int64_t vega_store_view_len(const lg_str_view value) {
    if (value.len < 0 || (value.ptr == NULL && value.len != 0)) return -1;
    return value.len;
}
