/* Runtime del lenguaje (v0). Se incluye al inicio de todo programa generado.
 * Requiere GCC o Clang (usa expresiones de sentencia ({ ... })).
 *
 * Memoria: un lg_str con heap=1 es dueño de su buffer; con heap=0 es una vista
 * (literal estático o copia prestada). Solo el dueño libera. El compilador
 * decide quién es el dueño con banderas de dueño por variable (ver backend). */
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <ctype.h>
#include <signal.h>
#include <unistd.h>
#include <sys/random.h>
#include <sys/types.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <netinet/in.h>
#include <arpa/inet.h>

typedef struct lg_str { const char *ptr; int64_t len; uint8_t heap; } lg_str;
/* Vista FFI no propietaria: no expone heap ni una operación de liberación. */
typedef struct lg_str_view { const char *ptr; int64_t len; } lg_str_view;
typedef uint8_t lg_unit;
typedef struct lg_Error { lg_str msg; } lg_Error;

static inline lg_str lg_lit(const char *p, int64_t n) {
    lg_str s = { p, n, 0 };
    return s;
}

__attribute__((noreturn)) static inline void lg_panic(const char *m) {
    fprintf(stderr, "panic: %s\n", m);
    exit(101);
}

#ifdef LG_TEST_MEMORY_ACCOUNTING
static size_t lg_test_allocations = 0;
static size_t lg_test_frees = 0;
static uint64_t lg_test_dynamic_ids_created = 0;
static uint64_t lg_test_dynamic_ids_retired = 0;
static bool lg_test_fail_next_allocation = false;
#define LG_TEST_ALLOC_HIT() (++lg_test_allocations)
#define LG_TEST_FAIL_ALLOCATION() (lg_test_fail_next_allocation ? (lg_test_fail_next_allocation = false, true) : false)
#define LG_TEST_FREE_HIT() (++lg_test_frees)
#define LG_TEST_DYNAMIC_ID_CREATED() (++lg_test_dynamic_ids_created)
#define LG_TEST_DYNAMIC_ID_RETIRED() (++lg_test_dynamic_ids_retired)
#else
#define LG_TEST_ALLOC_HIT() ((void)0)
#define LG_TEST_FAIL_ALLOCATION() (false)
#define LG_TEST_FREE_HIT() ((void)0)
#define LG_TEST_DYNAMIC_ID_CREATED() ((void)0)
#define LG_TEST_DYNAMIC_ID_RETIRED() ((void)0)
#endif

/* Identidad no reutilizable de cada elemento dinámico que entra en un
 * contenedor. El ID de slot se retira al destruir o mover el elemento fuera. */
static uint64_t lg_dynamic_id_counter = 1;

static inline uint64_t lg_dynamic_id_next(void) {
    uint64_t id = __atomic_fetch_add(&lg_dynamic_id_counter, 1, __ATOMIC_RELAXED);
    if (id == 0 || id == UINT64_MAX) {
        lg_panic("se agotaron los IDs de elementos dinámicos");
    }
    LG_TEST_DYNAMIC_ID_CREATED();
    return id;
}

static inline void lg_dynamic_id_retire(uint64_t *id) {
    if (id == NULL || *id == 0) {
        lg_panic("ID dinámico ausente o destruido dos veces");
    }
    *id = 0;
    LG_TEST_DYNAMIC_ID_RETIRED();
}

static inline void *lg_alloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) lg_panic("sin memoria");
    LG_TEST_ALLOC_HIT();
    return p;
}

/* Variante recuperable del asignador: no altera el estado del llamador
 * cuando malloc falla. Las operaciones de ownership pueden preparar primero
 * el nuevo buffer y publicar el nuevo propietario solo tras el éxito. */
static inline void *lg_try_alloc(size_t n) {
    if (LG_TEST_FAIL_ALLOCATION()) return NULL;
    void *p = malloc(n ? n : 1);
    if (p) LG_TEST_ALLOC_HIT();
    return p;
}

static inline void *lg_realloc(void *p, size_t n) {
    void *q = realloc(p, n ? n : 1);
    if (!q) lg_panic("sin memoria");
    if (!p) LG_TEST_ALLOC_HIT();
    return q;
}

static inline void lg_free(void *p) {
    if (p) {
        LG_TEST_FREE_HIT();
        free(p);
    }
}

/* Interfaz estable del asignador consumida por los destructores verificados
 * y por el almacenamiento de List/Map. La implementación predeterminada
 * conserva el contador de pruebas y delega en lg_alloc/lg_realloc/lg_free. */
static inline void *lg_runtime_alloc(size_t n) { return lg_alloc(n); }
static inline void *lg_runtime_realloc(void *p, size_t n) { return lg_realloc(p, n); }
static inline void lg_runtime_free(void *p) { lg_free(p); }

static inline uint64_t lg_runtime_hash_seed(void) {
    uint64_t seed = 0;
    size_t offset = 0;
    while (offset < sizeof seed) {
        ssize_t count = getrandom((unsigned char *)&seed + offset, sizeof seed - offset, 0);
        if (count < 0 && errno == EINTR) {
            continue;
        }
        if (count <= 0) {
            lg_panic("no se pudo obtener una semilla aleatoria para Map");
        }
        offset += (size_t)count;
    }
    return seed;
}

static inline uint64_t lg_hash_mix(uint64_t seed, uint64_t hash) {
    uint64_t value = hash ^ seed;
    value ^= value >> 30;
    value *= UINT64_C(0xbf58476d1ce4e5b9);
    value ^= value >> 27;
    value *= UINT64_C(0x94d049bb133111eb);
    return value ^ (value >> 31);
}

/* Todas las rutas de destrucción pasan por esta interfaz de runtime. Los
 * backends no manipulan directamente el registro de IDs ni liberan buffers
 * de contenedores por separado. */
static inline void lg_runtime_retire_id(uint64_t *id) {
    lg_dynamic_id_retire(id);
}

static inline void lg_runtime_release_list_storage(void *elements, void *ids) {
    lg_runtime_free(elements);
    lg_runtime_free(ids);
}

static inline void lg_runtime_release_map_storage(void *entries, void *index) {
    lg_runtime_free(entries);
    lg_runtime_free(index);
}

static inline void lg_runtime_drop_external(void **handle, void (*drop)(void *)) {
    if (handle != NULL && *handle != NULL) {
        drop(*handle);
        *handle = NULL;
    }
}

/* Valida la forma física antes de cualquier lectura, copia o liberación.
 * No puede probar la validez de una dirección arbitraria, pero evita que una
 * longitud negativa, un puntero nulo o un flag de ownership corrupto lleguen
 * a memcpy/free. */
static inline void lg_str_validate(lg_str s) {
    if (s.len < 0 || s.heap > 1 || (s.len > 0 && s.ptr == NULL) || (s.heap == 1 && s.ptr == NULL)) {
        lg_panic("representacion lg_str invalida");
    }
    if ((uint64_t)s.len >= (uint64_t)SIZE_MAX) {
        lg_panic("longitud lg_str fuera de rango");
    }
}

/* Transferencia física de ownership: el origen queda inerte y nunca vuelve
 * a liberar el buffer transferido. */
static inline lg_str lg_move_str(lg_str *source) {
    if (source == NULL) lg_panic("origen lg_str nulo");
    lg_str_validate(*source);
    lg_str moved = *source;
    source->ptr = NULL;
    source->len = 0;
    source->heap = 0;
    return moved;
}

static inline void lg_drop_str(lg_str *s) {
    if (s == NULL) lg_panic("destino lg_str nulo");
    lg_str_validate(*s);
    if (s->heap) {
        if (s->ptr == NULL) lg_panic("String propietario sin buffer");
        lg_runtime_free((void *)s->ptr);
    }
    /* Drop idempotente sobre el slot ya consumido. */
    s->ptr = NULL;
    s->len = 0;
    s->heap = 0;
}

/* Copia profunda: una vista estática se comparte; un buffer propio se duplica. */
static inline lg_str lg_clone_str(lg_str s) {
    lg_str_validate(s);
    if (!s.heap) return s;
    if ((uint64_t)s.len + 1u > (uint64_t)SIZE_MAX) {
        lg_panic("String demasiado grande para clonar");
    }
    char *p = (char *)lg_alloc((size_t)s.len + 1);
    if (s.len) memcpy(p, s.ptr, (size_t)s.len);
    p[s.len] = 0;
    lg_str r = { p, s.len, 1 };
    return r;
}

static inline lg_str lg_str_concat(lg_str a, lg_str b) {
    lg_str_validate(a);
    lg_str_validate(b);
    if (a.len > INT64_MAX - b.len ||
        (uint64_t)a.len + (uint64_t)b.len + 1u > (uint64_t)SIZE_MAX) {
        lg_panic("String demasiado grande para concatenar");
    }
    int64_t len = a.len + b.len;
    char *p = (char *)lg_alloc((size_t)len + 1);
    if (a.len) memcpy(p, a.ptr, (size_t)a.len);
    if (b.len) memcpy(p + a.len, b.ptr, (size_t)b.len);
    p[len] = 0;
    lg_str s = { p, len, 1 };
    return s;
}

/* Concat recuperable: *out queda inerte ante cualquier error y los
 * operandos conservan intactos sus propietarios. Nunca publica medio valor. */
static inline bool lg_try_str_concat(lg_str a, lg_str b, lg_str *out) {
    if (out == NULL) return false;
    *out = (lg_str){ NULL, 0, 0 };
    lg_str_validate(a);
    lg_str_validate(b);
    if (a.len > INT64_MAX - b.len ||
        (uint64_t)a.len + (uint64_t)b.len + 1u > (uint64_t)SIZE_MAX) {
        return false;
    }
    int64_t len = a.len + b.len;
    char *buffer = (char *)lg_try_alloc((size_t)len + 1);
    if (buffer == NULL) return false;
    if (a.len) memcpy(buffer, a.ptr, (size_t)a.len);
    if (b.len) memcpy(buffer + a.len, b.ptr, (size_t)b.len);
    buffer[len] = 0;
    *out = (lg_str){ buffer, len, 1 };
    return true;
}

static inline bool lg_str_eq(lg_str a, lg_str b) {
    lg_str_validate(a);
    lg_str_validate(b);
    return a.len == b.len && (a.len == 0 || memcmp(a.ptr, b.ptr, (size_t)a.len) == 0);
}

static inline lg_unit lg_print_str(lg_str s) {
    lg_str_validate(s);
    if (s.len) fwrite(s.ptr, 1, (size_t)s.len, stdout);
    fputc('\n', stdout);
    return 0;
}
static inline lg_unit lg_print_int(int64_t v) { printf("%lld\n", (long long)v); return 0; }
static inline lg_unit lg_print_float(double v) { printf("%g\n", v); return 0; }
static inline lg_unit lg_print_bool(bool v) { puts(v ? "true" : "false"); return 0; }

static inline lg_str lg_int_to_str(int64_t v) {
    char buf[32];
    int n = snprintf(buf, sizeof buf, "%lld", (long long)v);
    char *p = (char *)lg_alloc((size_t)n + 1);
    memcpy(p, buf, (size_t)n + 1);
    lg_str s = { p, n, 1 };
    return s;
}
static inline lg_str lg_float_to_str(double v) {
    char buf[64];
    int n = snprintf(buf, sizeof buf, "%g", v);
    char *p = (char *)lg_alloc((size_t)n + 1);
    memcpy(p, buf, (size_t)n + 1);
    lg_str s = { p, n, 1 };
    return s;
}
static inline lg_str lg_bool_to_str(bool v) {
    return v ? lg_lit("true", 4) : lg_lit("false", 5);
}

static inline int64_t lg_idiv(int64_t a, int64_t b) {
    if (b == 0) lg_panic("division por cero");
    return a / b;
}
static inline int64_t lg_imod(int64_t a, int64_t b) {
    if (b == 0) lg_panic("modulo por cero");
    return a % b;
}

static inline uint64_t lg_hash_int(int64_t v) {
    uint64_t x = (uint64_t)v;
    x ^= x >> 33;
    x *= 0xff51afd7ed558ccdULL;
    x ^= x >> 33;
    x *= 0xc4ceb9fe1a85ec53ULL;
    x ^= x >> 33;
    return x;
}
static inline uint64_t lg_hash_str(lg_str s) {
    lg_str_validate(s);
    uint64_t h = 1469598103934665603ULL;
    for (int64_t i = 0; i < s.len; i++) {
        h ^= (unsigned char)s.ptr[i];
        h *= 1099511628211ULL;
    }
    return h;
}

static inline lg_Error lg_error(lg_str m) {
    lg_Error e = { m };
    return e;
}
static inline void lg_drop_Error(lg_Error *e) { lg_drop_str(&e->msg); }
static inline lg_Error lg_clone_Error(lg_Error e) {
    e.msg = lg_clone_str(e.msg);
    return e;
}

