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

/* ---------- Librería estándar de confianza: fs ----------
 * Todo lo "inseguro" (FILE*, buffers) queda encerrado aquí. El programa en el
 * lenguaje solo ve valores con tipo y dueño: Result[String, Error], etc. */

/* Copia con NUL final para pasar a la libc. NULL si el texto contiene un NUL
 * interno (evita rutas truncadas silenciosamente). */
static inline char *lg_cstr(lg_str s) {
    lg_str_validate(s);
    if (s.len && memchr(s.ptr, 0, (size_t)s.len)) return NULL;
    char *p = (char *)lg_alloc((size_t)s.len + 1);
    if (s.len) memcpy(p, s.ptr, (size_t)s.len);
    p[s.len] = 0;
    return p;
}

static inline lg_Error lg_err_lit(const char *m) {
    return lg_error(lg_lit(m, (int64_t)strlen(m)));
}

/* Conversión estricta de texto a entero: no acepta sufijos ni overflow. */
static inline bool lg_str_to_int(lg_str text, int64_t *out, lg_Error *err) {
    char *p = lg_cstr(text);
    if (!p) {
        *err = lg_err_lit("texto numerico invalido");
        return false;
    }
    errno = 0;
    char *end = NULL;
    long long value = strtoll(p, &end, 10);
    bool invalid = (end == p) || (*end != '\0') || (errno == ERANGE);
    lg_free(p);
    if (invalid) {
        *err = lg_err_lit("texto no es un entero valido");
        return false;
    }
    *out = (int64_t)value;
    return true;
}

/* Error con el motivo del sistema: "<ruta>: <strerror>" (buffer propio). */
static inline lg_Error lg_err_errno(const char *what) {
    const char *e = strerror(errno);
    size_t n = strlen(what) + 2 + strlen(e);
    char *p = (char *)lg_alloc(n + 1);
    snprintf(p, n + 1, "%s: %s", what, e);
    lg_str s = { p, (int64_t)n, 1 };
    return lg_error(s);
}

static inline bool lg_fs_exists(lg_str path) {
    char *p = lg_cstr(path);
    if (!p) return false;
    FILE *f = fopen(p, "rb");
    lg_free(p);
    if (!f) return false;
    fclose(f);
    return true;
}

static inline bool lg_fs_read_to_string(lg_str path, lg_str *out, lg_Error *err) {
    char *p = lg_cstr(path);
    if (!p) {
        *err = lg_err_lit("ruta invalida (contiene un caracter nulo)");
        return false;
    }
    FILE *f = fopen(p, "rb");
    if (!f) {
        *err = lg_err_errno(p);
        lg_free(p);
        return false;
    }
    lg_free(p);
    size_t cap = 4096, len = 0;
    char *buf = (char *)lg_alloc(cap + 1);
    for (;;) {
        if (len == cap) {
            cap *= 2;
            buf = (char *)lg_realloc(buf, cap + 1);
        }
        size_t n = fread(buf + len, 1, cap - len, f);
        if (n == 0) break;
        len += n;
    }
    if (ferror(f)) {
        lg_free(buf);
        fclose(f);
        *err = lg_err_lit("error de lectura");
        return false;
    }
    fclose(f);
    buf[len] = 0;
    lg_str s = { buf, (int64_t)len, 1 };
    *out = s;
    return true;
}

static inline bool lg_fs_write(lg_str path, lg_str data, lg_Error *err) {
    char *p = lg_cstr(path);
    if (!p) {
        *err = lg_err_lit("ruta invalida (contiene un caracter nulo)");
        return false;
    }
    FILE *f = fopen(p, "wb");
    if (!f) {
        *err = lg_err_errno(p);
        lg_free(p);
        return false;
    }
    lg_free(p);
    if (data.len && fwrite(data.ptr, 1, (size_t)data.len, f) != (size_t)data.len) {
        fclose(f);
        *err = lg_err_lit("error de escritura");
        return false;
    }
    if (fclose(f) != 0) {
        *err = lg_err_lit("error al cerrar el archivo");
        return false;
    }
    return true;
}

/* ---------- Librería estándar de confianza: net (TCP + HTTP/1.1 mínimo) ----------
 * Solo POSIX (Linux, macOS). Bloqueante y de un solo hilo por ahora.
 * Protecciones: límites de tamaño, tiempos de espera, validación estricta de la
 * petición (se rechaza Transfer-Encoding y Content-Length ambiguo para evitar
 * "request smuggling") y rechazo de saltos de línea en cabeceras de respuesta
 * (inyección de cabeceras). Ninguna función hace panic por entrada externa. */
#define LG_NET_MAX_HEAD 65536
#define LG_NET_MAX_BODY (1 << 20)
#define LG_NET_TIMEOUT_SEC 5

typedef struct { int fd; } lg_Listener;
typedef struct { int fd; } lg_Conn;

static inline void lg_drop_Listener(lg_Listener *l) {
    if (l->fd >= 0) {
        close(l->fd);
        l->fd = -1;
    }
}
static inline lg_Listener lg_clone_Listener(lg_Listener l) {
    (void)l;
    lg_panic("un Listener no se puede clonar");
}
static inline void lg_drop_Conn(lg_Conn *c) {
    if (c->fd >= 0) {
        close(c->fd);
        c->fd = -1;
    }
}
static inline lg_Conn lg_clone_Conn(lg_Conn c) {
    (void)c;
    lg_panic("una Conn no se puede clonar");
}

static inline bool lg_net_listen(lg_str host, int64_t port, lg_Listener *out, lg_Error *err) {
    if (port < 0 || port > 65535) {
        *err = lg_err_lit("puerto fuera de rango");
        return false;
    }
    char *h = lg_cstr(host);
    if (!h) {
        *err = lg_err_lit("direccion invalida");
        return false;
    }
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof addr);
    addr.sin_family = AF_INET;
    addr.sin_port = htons((uint16_t)port);
    if (inet_pton(AF_INET, h, &addr.sin_addr) != 1) {
        lg_free(h);
        *err = lg_err_lit("direccion IPv4 invalida");
        return false;
    }
    lg_free(h);
    signal(SIGPIPE, SIG_IGN);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) {
        *err = lg_err_errno("socket");
        return false;
    }
    int one = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    if (bind(fd, (struct sockaddr *)&addr, sizeof addr) < 0) {
        *err = lg_err_errno("bind");
        close(fd);
        return false;
    }
    if (listen(fd, 64) < 0) {
        *err = lg_err_errno("listen");
        close(fd);
        return false;
    }
    out->fd = fd;
    return true;
}

static inline bool lg_net_accept(lg_Listener l, lg_Conn *out, lg_Error *err) {
    int fd;
    do {
        fd = accept(l.fd, NULL, NULL);
    } while (fd < 0 && errno == EINTR);
    if (fd < 0) {
        *err = lg_err_errno("accept");
        return false;
    }
    struct timeval tv;
    tv.tv_sec = LG_NET_TIMEOUT_SEC;
    tv.tv_usec = 0;
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv);
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof tv);
    out->fd = fd;
    return true;
}

static inline lg_str lg_net_copy(const char *p, size_t n) {
    char *b = (char *)lg_alloc(n + 1);
    if (n) memcpy(b, p, n);
    b[n] = 0;
    lg_str s = { b, (int64_t)n, 1 };
    return s;
}

static inline bool lg_net_ieq(const char *a, size_t an, const char *b, size_t bn) {
    if (an != bn) return false;
    for (size_t i = 0; i < an; i++) {
        if (tolower((unsigned char)a[i]) != tolower((unsigned char)b[i])) return false;
    }
    return true;
}

/* Busca una cabecera (sin distinguir mayúsculas) en el bloque "Nombre: valor\r\n...".
 * Devuelve una copia propia del valor, sin espacios en los extremos. */
static inline bool lg_net_header(lg_str headers, lg_str name, lg_str *out) {
    const char *p = headers.ptr;
    const char *end = headers.ptr + headers.len;
    while (p < end) {
        const char *eol = (const char *)memchr(p, '\n', (size_t)(end - p));
        const char *line_end = eol ? eol : end;
        const char *le = line_end;
        if (le > p && le[-1] == '\r') le--;
        const char *colon = (const char *)memchr(p, ':', (size_t)(le - p));
        if (colon && lg_net_ieq(p, (size_t)(colon - p), name.ptr, (size_t)name.len)) {
            const char *v = colon + 1;
            while (v < le && (*v == ' ' || *v == '\t')) v++;
            const char *ve = le;
            while (ve > v && (ve[-1] == ' ' || ve[-1] == '\t')) ve--;
            *out = lg_net_copy(v, (size_t)(ve - v));
            return true;
        }
        p = eol ? eol + 1 : end;
    }
    return false;
}

static inline bool lg_net_fail(int fd_unused, char *buf, lg_Error *err, const char *msg) {
    (void)fd_unused;
    lg_free(buf);
    *err = lg_err_lit(msg);
    return false;
}

/* Lee y valida una petición HTTP/1.x. method, path (sin query), headers (texto
 * crudo "Nombre: valor\r\n...") y body salen como textos con dueño. */
static inline bool lg_net_read_request(lg_Conn c, lg_str *method, lg_str *path, lg_str *headers,
                                       lg_str *body, lg_Error *err) {
    size_t cap = 4096, len = 0, head_end = 0;
    bool have_head = false;
    char *buf = (char *)lg_alloc(cap + 1);
    while (!have_head) {
        if (len >= LG_NET_MAX_HEAD) return lg_net_fail(c.fd, buf, err, "cabeceras demasiado grandes");
        if (len == cap) {
            cap *= 2;
            buf = (char *)lg_realloc(buf, cap + 1);
        }
        ssize_t n = recv(c.fd, buf + len, cap - len, 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            if (errno == EAGAIN || errno == EWOULDBLOCK) return lg_net_fail(c.fd, buf, err, "tiempo de espera agotado");
            lg_free(buf);
            *err = lg_err_errno("recv");
            return false;
        }
        if (n == 0) return lg_net_fail(c.fd, buf, err, len ? "peticion incompleta" : "conexion cerrada");
        size_t from = len >= 3 ? len - 3 : 0;
        len += (size_t)n;
        for (size_t i = from; i + 3 < len; i++) {
            if (buf[i] == '\r' && buf[i + 1] == '\n' && buf[i + 2] == '\r' && buf[i + 3] == '\n') {
                head_end = i;
                have_head = true;
                break;
            }
        }
    }
    if (memchr(buf, 0, head_end)) return lg_net_fail(c.fd, buf, err, "peticion invalida (byte nulo)");

    /* Línea de petición: METODO SP destino SP HTTP/1.x */
    char *line_end = (char *)memchr(buf, '\r', head_end + 1);
    size_t rl = line_end ? (size_t)(line_end - buf) : head_end;
    char *sp1 = (char *)memchr(buf, ' ', rl);
    if (!sp1) return lg_net_fail(c.fd, buf, err, "linea de peticion invalida");
    char *sp2 = (char *)memchr(sp1 + 1, ' ', rl - (size_t)(sp1 + 1 - buf));
    if (!sp2) return lg_net_fail(c.fd, buf, err, "linea de peticion invalida");
    size_t mlen = (size_t)(sp1 - buf);
    if (mlen == 0 || mlen > 16) return lg_net_fail(c.fd, buf, err, "metodo invalido");
    for (size_t i = 0; i < mlen; i++) {
        if (!(buf[i] >= 'A' && buf[i] <= 'Z')) return lg_net_fail(c.fd, buf, err, "metodo invalido");
    }
    const char *tgt = sp1 + 1;
    size_t tlen = (size_t)(sp2 - tgt);
    if (tlen == 0 || tlen > 8192 || tgt[0] != '/') return lg_net_fail(c.fd, buf, err, "destino invalido");
    for (size_t i = 0; i < tlen; i++) {
        unsigned char ch = (unsigned char)tgt[i];
        if (ch < 0x21 || ch == 0x7f) return lg_net_fail(c.fd, buf, err, "destino invalido");
    }
    const char *ver = sp2 + 1;
    size_t vlen = rl - (size_t)(ver - buf);
    if (!(vlen == 8 && (memcmp(ver, "HTTP/1.1", 8) == 0 || memcmp(ver, "HTTP/1.0", 8) == 0)))
        return lg_net_fail(c.fd, buf, err, "version HTTP no soportada");
    const char *q = (const char *)memchr(tgt, '?', tlen);
    size_t plen = q ? (size_t)(q - tgt) : tlen;

    /* Cabeceras (todo lo que sigue a la línea de petición) */
    size_t hstart = rl + 2 <= head_end + 2 ? rl + 2 : head_end;
    if (hstart > head_end) hstart = head_end;
    size_t hlen = head_end > hstart ? head_end - hstart : 0;
    lg_str hs = { buf + hstart, (int64_t)hlen, 0 };

    lg_str te;
    if (lg_net_header(hs, lg_lit("Transfer-Encoding", 17), &te)) {
        lg_drop_str(&te);
        return lg_net_fail(c.fd, buf, err, "Transfer-Encoding no soportado");
    }
    size_t clen = 0;
    lg_str cl;
    if (lg_net_header(hs, lg_lit("Content-Length", 14), &cl)) {
        bool bad = cl.len == 0 || cl.len > 9;
        for (int64_t i = 0; !bad && i < cl.len; i++) {
            if (cl.ptr[i] < '0' || cl.ptr[i] > '9') bad = true;
        }
        if (!bad) {
            for (int64_t i = 0; i < cl.len; i++) clen = clen * 10 + (size_t)(cl.ptr[i] - '0');
            if (clen > LG_NET_MAX_BODY) bad = true;
        }
        lg_drop_str(&cl);
        if (bad) return lg_net_fail(c.fd, buf, err, "Content-Length invalido o demasiado grande");
        /* una segunda Content-Length distinta sería ambigua */
        const char *p2 = hs.ptr;
        int count = 0;
        const char *e2 = hs.ptr + hs.len;
        while (p2 < e2) {
            const char *eol = (const char *)memchr(p2, '\n', (size_t)(e2 - p2));
            const char *le = eol ? eol : e2;
            if (le > p2 && le[-1] == '\r') le--;
            const char *colon = (const char *)memchr(p2, ':', (size_t)(le - p2));
            if (colon && lg_net_ieq(p2, (size_t)(colon - p2), "Content-Length", 14)) count++;
            p2 = eol ? eol + 1 : e2;
        }
        if (count > 1) return lg_net_fail(c.fd, buf, err, "Content-Length repetido");
    }

    /* Cuerpo */
    size_t body_start = head_end + 4;
    size_t have = len > body_start ? len - body_start : 0;
    if (have > clen) have = clen;
    char *bb = (char *)lg_alloc(clen + 1);
    if (have) memcpy(bb, buf + body_start, have);
    while (have < clen) {
        ssize_t n = recv(c.fd, bb + have, clen - have, 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            lg_free(bb);
            if (errno == EAGAIN || errno == EWOULDBLOCK) return lg_net_fail(c.fd, buf, err, "tiempo de espera agotado");
            lg_free(buf);
            *err = lg_err_errno("recv");
            return false;
        }
        if (n == 0) {
            lg_free(bb);
            return lg_net_fail(c.fd, buf, err, "cuerpo incompleto");
        }
        have += (size_t)n;
    }
    bb[clen] = 0;
    lg_str b = { bb, (int64_t)clen, 1 };

    *method = lg_net_copy(buf, mlen);
    *path = lg_net_copy(tgt, plen);
    *headers = lg_net_copy(buf + hstart, hlen);
    *body = b;
    lg_free(buf);
    return true;
}

static inline const char *lg_net_reason(int64_t s) {
    switch (s) {
        case 200: return "OK";
        case 201: return "Created";
        case 204: return "No Content";
        case 301: return "Moved Permanently";
        case 302: return "Found";
        case 400: return "Bad Request";
        case 401: return "Unauthorized";
        case 403: return "Forbidden";
        case 404: return "Not Found";
        case 405: return "Method Not Allowed";
        case 409: return "Conflict";
        case 500: return "Internal Server Error";
        default: return "Status";
    }
}

static inline bool lg_net_send_all(int fd, const char *p, size_t n) {
    while (n > 0) {
        ssize_t k = send(fd, p, n, MSG_NOSIGNAL);
        if (k < 0) {
            if (errno == EINTR) continue;
            return false;
        }
        p += k;
        n -= (size_t)k;
    }
    return true;
}

static inline bool lg_net_respond_with(lg_Conn c, int64_t status, lg_str ctype, lg_str body, lg_Error *err) {
    if (status < 100 || status > 599) {
        *err = lg_err_lit("codigo de estado invalido");
        return false;
    }
    for (int64_t i = 0; i < ctype.len; i++) {
        if (ctype.ptr[i] == '\r' || ctype.ptr[i] == '\n' || ctype.ptr[i] == 0) {
            *err = lg_err_lit("Content-Type invalido (contiene saltos de linea)");
            return false;
        }
    }
    char head[512];
    int hn = snprintf(head, sizeof head,
                      "HTTP/1.1 %d %s\r\nContent-Type: %.*s\r\nContent-Length: %lld\r\nConnection: close\r\n\r\n",
                      (int)status, lg_net_reason(status), (int)ctype.len, ctype.ptr, (long long)body.len);
    if (hn < 0 || (size_t)hn >= sizeof head) {
        *err = lg_err_lit("Content-Type demasiado largo");
        return false;
    }
    if (!lg_net_send_all(c.fd, head, (size_t)hn) ||
        (body.len > 0 && !lg_net_send_all(c.fd, body.ptr, (size_t)body.len))) {
        *err = lg_err_errno("send");
        return false;
    }
    return true;
}

static inline bool lg_net_respond(lg_Conn c, int64_t status, lg_str body, lg_Error *err) {
    return lg_net_respond_with(c, status, lg_lit("text/plain; charset=utf-8", 25), body, err);
}


/* OwnerId físico para el backend Resource SSA. A diferencia de lg_str, este
 * contenedor lleva la identidad verificada a través de parámetros own y
 * retornos C por valor. El estado active impide consumir dos veces el token. */
typedef struct lg_owner_id {
    uint32_t function;
    uint32_t index;
    uint32_t kind;
} lg_owner_id;

#define LG_OWNER_ID_DYNAMIC_KIND UINT32_MAX
static uint64_t lg_dynamic_owner_counter = 1;

static inline lg_owner_id lg_dynamic_owner_id_next(void) {
    uint64_t id = __atomic_fetch_add(&lg_dynamic_owner_counter, 1, __ATOMIC_RELAXED);
    if (id == 0 || id == UINT64_MAX) {
        lg_panic("se agotaron los OwnerId dinamicos");
    }
    return (lg_owner_id){
        .function = (uint32_t)(id >> 32),
        .index = (uint32_t)id,
        .kind = LG_OWNER_ID_DYNAMIC_KIND
    };
}

typedef struct lg_owned_str {
    lg_str value;
    lg_owner_id owner;
    uint8_t active;
} lg_owned_str;

static inline bool lg_owner_id_equal(lg_owner_id left, lg_owner_id right) {
    return left.function == right.function
        && left.index == right.index
        && left.kind == right.kind;
}

static inline lg_owned_str lg_owned_str_init(
    lg_str value, uint32_t function, uint32_t index, uint32_t kind
) {
    lg_str_validate(value);
    lg_owned_str result = {
        .value = value,
        .owner = { function, index, kind },
        .active = 1
    };
    return result;
}

static inline void lg_owned_str_validate(const lg_owned_str *value) {
    if (value == NULL || value->active > 1) {
        lg_panic("estado lg_owned_str invalido");
    }
    if (value->active) {
        lg_str_validate(value->value);
    } else if (value->value.ptr != NULL || value->value.len != 0 || value->value.heap != 0
        || value->owner.function != 0 || value->owner.index != 0 || value->owner.kind != 0) {
        lg_panic("lg_owned_str inactivo conserva buffer o OwnerId");
    }
}

/* La transferencia conserva los tres componentes de OwnerId sin regenerarlos. */
static inline lg_owned_str lg_owned_str_move(lg_owned_str *source) {
    lg_owned_str_validate(source);
    if (!source->active) {
        lg_panic("transferencia de lg_owned_str inactivo");
    }
    lg_owned_str result = *source;
    source->value = (lg_str){ NULL, 0, 0 };
    source->owner = (lg_owner_id){ 0, 0, 0 };
    source->active = 0;
    return result;
}

/* read produce una vista lg_str sin copiar ni transferir el propietario. */
static inline lg_str lg_owned_str_borrow(const lg_owned_str *source) {
    lg_owned_str_validate(source);
    if (!source->active) {
        lg_panic("prestamo de lg_owned_str inactivo");
    }
    return source->value;
}

static inline void lg_owned_str_drop(lg_owned_str *value) {
    lg_owned_str_validate(value);
    if (value->active) {
        lg_drop_str(&value->value);
        value->owner = (lg_owner_id){ 0, 0, 0 };
        value->active = 0;
    }
}

static inline lg_owned_str lg_owned_str_clone_dynamic(const lg_owned_str *source) {
    lg_owned_str_validate(source);
    if (!source->active) {
        lg_panic("clonacion de lg_owned_str inactivo");
    }
    lg_owner_id owner = lg_dynamic_owner_id_next();
    return lg_owned_str_init(
        lg_clone_str(source->value),
        owner.function,
        owner.index,
        owner.kind
    );
}

typedef struct lg_list_i64 {
    int64_t *ptr;
    uint64_t *ids;
    int64_t len;
    int64_t cap;
} lg_list_i64;

typedef struct lg_list_i64_view {
    const int64_t *ptr;
    int64_t len;
} lg_list_i64_view;

typedef struct lg_option_i64 {
    bool is_some;
    int64_t value;
} lg_option_i64;

static inline void lg_list_i64_validate(const lg_list_i64 *list) {
    if (list == NULL || list->len < 0 || list->cap < 0 || list->len > list->cap) {
        lg_panic("estado lg_list_i64 invalido");
    }
    if (list->cap == 0) {
        if (list->len != 0 || list->ptr != NULL || list->ids != NULL) {
            lg_panic("buffer lg_list_i64 invalido");
        }
        return;
    }
    if (list->ptr == NULL || list->ids == NULL) {
        lg_panic("buffer lg_list_i64 ausente");
    }
    for (int64_t i = 0; i < list->len; i++) {
        if (list->ids[i] == 0) {
            lg_panic("ID de elemento lg_list_i64 ausente");
        }
    }
}

static inline bool lg_list_i64_reserve(lg_list_i64 *list, int64_t requested) {
    lg_list_i64_validate(list);
    if (requested < 0) {
        lg_panic("capacidad lg_list_i64 fuera de rango");
    }
    if (requested <= list->cap) {
        return true;
    }
    int64_t capacity = list->cap > 0 ? list->cap : 4;
    while (capacity < requested) {
        if (capacity > INT64_MAX / 2) {
            capacity = requested;
            break;
        }
        capacity *= 2;
    }
    if ((uint64_t)capacity > SIZE_MAX / sizeof(int64_t)
        || (uint64_t)capacity > SIZE_MAX / sizeof(uint64_t)) {
        lg_panic("tamaño de lg_list_i64 fuera de rango");
    }
    size_t value_bytes = (size_t)capacity * sizeof(int64_t);
    size_t id_bytes = (size_t)capacity * sizeof(uint64_t);
    int64_t *values = lg_try_alloc(value_bytes);
    if (values == NULL) {
        return false;
    }
    uint64_t *ids = lg_try_alloc(id_bytes);
    if (ids == NULL) {
        lg_runtime_free(values);
        return false;
    }
    if (list->len > 0) {
        memcpy(values, list->ptr, (size_t)list->len * sizeof(int64_t));
        memcpy(ids, list->ids, (size_t)list->len * sizeof(uint64_t));
    }
    lg_runtime_release_list_storage(list->ptr, list->ids);
    list->ptr = values;
    list->ids = ids;
    list->cap = capacity;
    return true;
}

static inline lg_list_i64 lg_list_i64_new(int64_t capacity) {
    if (capacity < 0) {
        lg_panic("capacidad lg_list_i64 negativa");
    }
    lg_list_i64 list = { 0 };
    if (!lg_list_i64_reserve(&list, capacity)) {
        lg_panic("sin memoria para lg_list_i64");
    }
    return list;
}

static inline void lg_list_i64_push(lg_list_i64 *list, int64_t value) {
    lg_list_i64_validate(list);
    if (list->len == INT64_MAX || !lg_list_i64_reserve(list, list->len + 1)) {
        lg_panic("sin memoria para agregar a lg_list_i64");
    }
    list->ptr[list->len] = value;
    list->ids[list->len] = lg_dynamic_id_next();
    list->len++;
}

static inline void lg_list_i64_set(lg_list_i64 *list, int64_t index, int64_t value) {
    lg_list_i64_validate(list);
    if (index < 0 || index >= list->len) {
        lg_panic("indice fuera de rango");
    }
    uint64_t next_id = lg_dynamic_id_next();
    lg_runtime_retire_id(&list->ids[index]);
    list->ptr[index] = value;
    list->ids[index] = next_id;
}

static inline lg_list_i64_view lg_list_i64_borrow(const lg_list_i64 *list) {
    lg_list_i64_validate(list);
    return (lg_list_i64_view){ .ptr = list->ptr, .len = list->len };
}

static inline void lg_list_i64_view_validate(lg_list_i64_view view) {
    if (view.len < 0 || (view.len > 0 && view.ptr == NULL)) {
        lg_panic("vista lg_list_i64 invalida");
    }
}

static inline int64_t lg_list_i64_at(lg_list_i64_view view, int64_t index) {
    lg_list_i64_view_validate(view);
    if (index < 0 || index >= view.len) {
        lg_panic("indice fuera de rango");
    }
    return view.ptr[index];
}

static inline lg_option_i64 lg_list_i64_get(lg_list_i64_view view, int64_t index) {
    lg_list_i64_view_validate(view);
    if (index < 0 || index >= view.len) {
        return (lg_option_i64){ .is_some = false, .value = 0 };
    }
    return (lg_option_i64){ .is_some = true, .value = view.ptr[index] };
}

static inline bool lg_list_i64_contains(lg_list_i64_view view, int64_t value) {
    lg_list_i64_view_validate(view);
    for (int64_t i = 0; i < view.len; i++) {
        if (view.ptr[i] == value) {
            return true;
        }
    }
    return false;
}

static inline lg_option_i64 lg_list_i64_pop(lg_list_i64 *list) {
    lg_list_i64_validate(list);
    if (list->len == 0) {
        return (lg_option_i64){ .is_some = false, .value = 0 };
    }
    list->len--;
    int64_t value = list->ptr[list->len];
    list->ptr[list->len] = 0;
    lg_runtime_retire_id(&list->ids[list->len]);
    return (lg_option_i64){ .is_some = true, .value = value };
}

static inline void lg_list_i64_clear(lg_list_i64 *list) {
    lg_list_i64_validate(list);
    for (int64_t i = list->len; i-- > 0;) {
        list->ptr[i] = 0;
        lg_runtime_retire_id(&list->ids[i]);
    }
    list->len = 0;
}

static inline lg_list_i64 lg_list_i64_clone(lg_list_i64_view source) {
    lg_list_i64_view_validate(source);
    lg_list_i64 result = lg_list_i64_new(source.len);
    for (int64_t i = 0; i < source.len; i++) {
        lg_list_i64_push(&result, source.ptr[i]);
    }
    return result;
}

static inline void lg_list_i64_drop(lg_list_i64 *list) {
    lg_list_i64_validate(list);
    lg_list_i64_clear(list);
    lg_runtime_release_list_storage(list->ptr, list->ids);
    *list = (lg_list_i64){ 0 };
}

typedef struct lg_owned_list_i64 {
    lg_list_i64 value;
    lg_owner_id owner;
    uint8_t active;
} lg_owned_list_i64;

static inline lg_owned_list_i64 lg_owned_list_i64_init(
    lg_list_i64 value, uint32_t function, uint32_t index, uint32_t kind
) {
    lg_list_i64_validate(&value);
    return (lg_owned_list_i64){
        .value = value,
        .owner = { function, index, kind },
        .active = 1
    };
}

static inline void lg_owned_list_i64_validate(const lg_owned_list_i64 *value) {
    if (value == NULL || value->active > 1) {
        lg_panic("estado lg_owned_list_i64 invalido");
    }
    if (value->active) {
        lg_list_i64_validate(&value->value);
    } else if (value->value.ptr != NULL || value->value.ids != NULL
        || value->value.len != 0 || value->value.cap != 0
        || value->owner.function != 0 || value->owner.index != 0 || value->owner.kind != 0) {
        lg_panic("lg_owned_list_i64 inactivo conserva almacenamiento o OwnerId");
    }
}

static inline lg_owned_list_i64 lg_owned_list_i64_move(lg_owned_list_i64 *source) {
    lg_owned_list_i64_validate(source);
    if (!source->active) {
        lg_panic("transferencia de lg_owned_list_i64 inactivo");
    }
    lg_owned_list_i64 result = *source;
    source->value = (lg_list_i64){ 0 };
    source->owner = (lg_owner_id){ 0, 0, 0 };
    source->active = 0;
    return result;
}

static inline lg_list_i64_view lg_owned_list_i64_borrow(const lg_owned_list_i64 *source) {
    lg_owned_list_i64_validate(source);
    if (!source->active) {
        lg_panic("prestamo de lg_owned_list_i64 inactivo");
    }
    return lg_list_i64_borrow(&source->value);
}

static inline lg_list_i64 *lg_owned_list_i64_mut(lg_owned_list_i64 *source) {
    lg_owned_list_i64_validate(source);
    if (!source->active) {
        lg_panic("mutacion de lg_owned_list_i64 inactivo");
    }
    return &source->value;
}

static inline void lg_owned_list_i64_drop(lg_owned_list_i64 *value) {
    lg_owned_list_i64_validate(value);
    if (value->active) {
        lg_list_i64_drop(&value->value);
        value->owner = (lg_owner_id){ 0, 0, 0 };
        value->active = 0;
    }
}

typedef struct lg_list_owned_str {
    lg_owned_str *ptr;
    uint64_t *ids;
    int64_t len;
    int64_t cap;
} lg_list_owned_str;

typedef struct lg_list_owned_str_view {
    const lg_owned_str *ptr;
    int64_t len;
} lg_list_owned_str_view;

static inline void lg_list_owned_str_validate(const lg_list_owned_str *list) {
    if (list == NULL || list->len < 0 || list->cap < 0 || list->len > list->cap) {
        lg_panic("estado lg_list_owned_str invalido");
    }
    if (list->cap == 0) {
        if (list->len != 0 || list->ptr != NULL || list->ids != NULL) {
            lg_panic("buffer lg_list_owned_str invalido");
        }
        return;
    }
    if (list->ptr == NULL || list->ids == NULL) {
        lg_panic("buffer lg_list_owned_str ausente");
    }
    for (int64_t i = 0; i < list->len; i++) {
        if (list->ids[i] == 0) {
            lg_panic("ID de elemento lg_list_owned_str ausente");
        }
        lg_owned_str_validate(&list->ptr[i]);
        if (!list->ptr[i].active) {
            lg_panic("String inactivo dentro de lg_list_owned_str");
        }
    }
}

static inline bool lg_list_owned_str_reserve(lg_list_owned_str *list, int64_t requested) {
    lg_list_owned_str_validate(list);
    if (requested < 0) {
        lg_panic("capacidad lg_list_owned_str fuera de rango");
    }
    if (requested <= list->cap) {
        return true;
    }
    int64_t capacity = list->cap > 0 ? list->cap : 4;
    while (capacity < requested) {
        if (capacity > INT64_MAX / 2) {
            capacity = requested;
            break;
        }
        capacity *= 2;
    }
    if ((uint64_t)capacity > SIZE_MAX / sizeof(lg_owned_str)
        || (uint64_t)capacity > SIZE_MAX / sizeof(uint64_t)) {
        lg_panic("tamaño de lg_list_owned_str fuera de rango");
    }
    lg_owned_str *values = lg_try_alloc((size_t)capacity * sizeof(lg_owned_str));
    if (values == NULL) {
        return false;
    }
    uint64_t *ids = lg_try_alloc((size_t)capacity * sizeof(uint64_t));
    if (ids == NULL) {
        lg_runtime_free(values);
        return false;
    }
    if (list->len > 0) {
        memcpy(values, list->ptr, (size_t)list->len * sizeof(lg_owned_str));
        memcpy(ids, list->ids, (size_t)list->len * sizeof(uint64_t));
    }
    lg_runtime_release_list_storage(list->ptr, list->ids);
    list->ptr = values;
    list->ids = ids;
    list->cap = capacity;
    return true;
}

static inline lg_list_owned_str lg_list_owned_str_new(int64_t capacity) {
    if (capacity < 0) {
        lg_panic("capacidad lg_list_owned_str negativa");
    }
    lg_list_owned_str list = { 0 };
    if (!lg_list_owned_str_reserve(&list, capacity)) {
        lg_panic("sin memoria para lg_list_owned_str");
    }
    return list;
}

static inline void lg_list_owned_str_push(lg_list_owned_str *list, lg_owned_str value) {
    lg_list_owned_str_validate(list);
    lg_owned_str_validate(&value);
    if (!value.active) {
        lg_panic("push de lg_owned_str inactivo");
    }
    if (list->len == INT64_MAX
        || !lg_list_owned_str_reserve(list, list->len + 1)) {
        lg_panic("sin memoria para agregar a lg_list_owned_str");
    }
    list->ptr[list->len] = value;
    list->ids[list->len] = lg_dynamic_id_next();
    list->len++;
}

static inline lg_list_owned_str_view lg_list_owned_str_borrow(
    const lg_list_owned_str *list
) {
    lg_list_owned_str_validate(list);
    return (lg_list_owned_str_view){ .ptr = list->ptr, .len = list->len };
}

static inline void lg_list_owned_str_view_validate(lg_list_owned_str_view view) {
    if (view.len < 0 || (view.len > 0 && view.ptr == NULL)) {
        lg_panic("vista lg_list_owned_str invalida");
    }
}

static inline bool lg_list_owned_str_contains(
    lg_list_owned_str_view view,
    lg_str value
) {
    lg_list_owned_str_view_validate(view);
    lg_str_validate(value);
    for (int64_t i = 0; i < view.len; i++) {
        if (lg_str_eq(lg_owned_str_borrow(&view.ptr[i]), value)) {
            return true;
        }
    }
    return false;
}

static inline bool lg_list_owned_str_pop(lg_list_owned_str *list, lg_owned_str *out) {
    lg_list_owned_str_validate(list);
    if (out == NULL) {
        lg_panic("destino pop de lg_list_owned_str nulo");
    }
    lg_owned_str_validate(out);
    if (out->active) {
        lg_panic("destino pop de lg_list_owned_str ya activo");
    }
    if (list->len == 0) {
        *out = (lg_owned_str){ 0 };
        return false;
    }
    int64_t index = list->len - 1;
    *out = list->ptr[index];
    list->ptr[index] = (lg_owned_str){ 0 };
    lg_runtime_retire_id(&list->ids[index]);
    list->len = index;
    return true;
}

static inline void lg_list_owned_str_clear(lg_list_owned_str *list) {
    lg_list_owned_str_validate(list);
    for (int64_t i = list->len; i-- > 0;) {
        lg_owned_str_drop(&list->ptr[i]);
        lg_runtime_retire_id(&list->ids[i]);
    }
    list->len = 0;
}

static inline lg_list_owned_str lg_list_owned_str_clone_dynamic(
    lg_list_owned_str_view source
) {
    lg_list_owned_str_view_validate(source);
    lg_list_owned_str result = lg_list_owned_str_new(source.len);
    for (int64_t i = 0; i < source.len; i++) {
        lg_list_owned_str_push(
            &result,
            lg_owned_str_clone_dynamic(&source.ptr[i])
        );
    }
    return result;
}

static inline void lg_list_owned_str_drop(lg_list_owned_str *list) {
    lg_list_owned_str_validate(list);
    lg_list_owned_str_clear(list);
    lg_runtime_release_list_storage(list->ptr, list->ids);
    *list = (lg_list_owned_str){ 0 };
}

typedef struct lg_owned_list_owned_str {
    lg_list_owned_str value;
    lg_owner_id owner;
    uint8_t active;
} lg_owned_list_owned_str;

static inline lg_owned_list_owned_str lg_owned_list_owned_str_init(
    lg_list_owned_str value,
    uint32_t function,
    uint32_t index,
    uint32_t kind
) {
    lg_list_owned_str_validate(&value);
    return (lg_owned_list_owned_str){
        .value = value,
        .owner = { function, index, kind },
        .active = 1
    };
}

static inline void lg_owned_list_owned_str_validate(
    const lg_owned_list_owned_str *value
) {
    if (value == NULL || value->active > 1) {
        lg_panic("estado lg_owned_list_owned_str invalido");
    }
    if (value->active) {
        lg_list_owned_str_validate(&value->value);
    } else if (value->value.ptr != NULL || value->value.ids != NULL
        || value->value.len != 0 || value->value.cap != 0
        || value->owner.function != 0 || value->owner.index != 0
        || value->owner.kind != 0) {
        lg_panic("lg_owned_list_owned_str inactivo conserva almacenamiento u OwnerId");
    }
}

static inline lg_owned_list_owned_str lg_owned_list_owned_str_move(
    lg_owned_list_owned_str *source
) {
    lg_owned_list_owned_str_validate(source);
    if (!source->active) {
        lg_panic("transferencia de lg_owned_list_owned_str inactivo");
    }
    lg_owned_list_owned_str moved = *source;
    source->value = (lg_list_owned_str){ 0 };
    source->owner = (lg_owner_id){ 0, 0, 0 };
    source->active = 0;
    return moved;
}

static inline lg_list_owned_str_view lg_owned_list_owned_str_borrow(
    const lg_owned_list_owned_str *source
) {
    lg_owned_list_owned_str_validate(source);
    if (!source->active) {
        lg_panic("prestamo de lg_owned_list_owned_str inactivo");
    }
    return lg_list_owned_str_borrow(&source->value);
}

static inline lg_list_owned_str *lg_owned_list_owned_str_mut(
    lg_owned_list_owned_str *source
) {
    lg_owned_list_owned_str_validate(source);
    if (!source->active) {
        lg_panic("mutacion de lg_owned_list_owned_str inactivo");
    }
    return &source->value;
}

static inline void lg_owned_list_owned_str_drop(lg_owned_list_owned_str *value) {
    lg_owned_list_owned_str_validate(value);
    if (value->active) {
        lg_list_owned_str_drop(&value->value);
        value->owner = (lg_owner_id){ 0, 0, 0 };
        value->active = 0;
    }
}

/* Verified DropGlue entry point for an owned List[String] value. */
static inline void lg_drop_List_Str(lg_owned_list_owned_str *value) {
    lg_owned_list_owned_str_drop(value);
}

/* C generado directamente desde Resource SSA verificada. */
typedef struct lg_Caja_Int lg_Caja_Int;
typedef struct lg_Caja_Str lg_Caja_Str;
typedef struct lg_Request lg_Request;
struct lg_Caja_Int {
    int64_t f_valor;
};
static inline lg_Caja_Int lg_move_Caja_Int(lg_Caja_Int *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Caja_Int moved = *source; memset(source, 0, sizeof(*source)); return moved; }
struct lg_Caja_Str {
    lg_owned_str f_valor;
};
static inline lg_Caja_Str lg_move_Caja_Str(lg_Caja_Str *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Caja_Str moved = *source; memset(source, 0, sizeof(*source)); return moved; }
struct lg_Request {
    lg_owned_str f_method;
    lg_owned_str f_path;
    lg_owned_str f_body;
    lg_owned_str f_headers;
};
static inline lg_Request lg_move_Request(lg_Request *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Request moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Caja_Int(lg_Caja_Int *value);
static inline void lg_drop_Caja_Str(lg_Caja_Str *value);
static inline void lg_drop_Request(lg_Request *value);
static inline int64_t lg_Map_Int_Int_key_view(int64_t key) { return key; }
static inline uint64_t lg_Map_Int_Int_hash(int64_t key) { return lg_hash_int(key); }
static inline bool lg_Map_Int_Int_eq(int64_t left, int64_t right) { return left == right; }
static inline void lg_Map_Int_Int_dropk(int64_t *key) { (void)key; }
static inline int64_t lg_Map_Int_Int_clonek(int64_t key) { return key; }
static inline void lg_Map_Int_Int_dropv(int64_t *value) { (void)value; }
static inline int64_t lg_Map_Int_Int_clonev(int64_t value) { return value; }
/* Plantilla de Map[K, V] (tabla hash con orden de inserción).
 * El generador sustituye: lg_Map_Int_Int (tipo C del mapa), Map_Int_Int (nombre mangled), int64_t, int64_t,
 * int64_t (vista de K), lg_option_i64 (Option[V]), lg_list_i64 (List[K]) y @LV@ (List[V]).
 * Antes de este texto el generador define, para cada instancia:
 *   lg_Map_Int_Int_key_view(K), lg_Map_Int_Int_hash(KV), lg_Map_Int_Int_eq(K, KV), lg_Map_Int_Int_dropk(K*), lg_Map_Int_Int_clonek(K),
 *   lg_Map_Int_Int_dropv(V*), lg_Map_Int_Int_clonev(V)
 * (los de drop/clone quedan vacíos si el tipo no tiene memoria propia).
 *
 * Diseño: `ents` guarda las entradas en orden de inserción (las borradas
 * quedan marcadas con live=0) e `idx` es una tabla de direccionamiento abierto
 * (-1 vacía, -2 borrada, >=0 posición en `ents`). Siempre queda al menos la
 * mitad de `idx` libre, así que toda búsqueda termina. */
typedef struct { int64_t key; int64_t val; uint64_t hash; uint64_t key_id; uint64_t value_id; uint8_t live; } lg_Map_Int_Int_ent;
typedef struct {
    lg_Map_Int_Int_ent *ents;
    int64_t n;
    int64_t ecap;
    int64_t *idx;
    int64_t icap;
    int64_t len;
    uint64_t seed;
} lg_Map_Int_Int;

static inline lg_Map_Int_Int lg_Map_Int_Int_new(void) {
    lg_Map_Int_Int m = { 0, 0, 0, 0, 0, 0, lg_runtime_hash_seed() };
    return m;
}

static inline void lg_Map_Int_Int_validate(const lg_Map_Int_Int *m) {
    if (m == NULL || m->n < 0 || m->len < 0 || m->len > m->n
        || m->ecap < m->n || m->icap < 0) {
        lg_panic("estado Map invalido");
    }
    if ((m->ecap == 0) != (m->ents == NULL)
        || (m->ecap == 0 && (m->n != 0 || m->len != 0))) {
        lg_panic("buffer de entradas Map invalido");
    }
    if ((m->icap == 0) != (m->idx == NULL)
        || (m->icap != 0 && (m->icap < 8 || (m->icap & (m->icap - 1)) != 0))) {
        lg_panic("indice Map invalido");
    }
    if ((m->ecap == 0) != (m->icap == 0)) {
        lg_panic("capacidades Map inconsistentes");
    }
}

static inline int64_t lg_Map_Int_Int_find(lg_Map_Int_Int m, int64_t key, uint64_t h) {
    lg_Map_Int_Int_validate(&m);
    if (m.icap == 0) return -1;
    uint64_t mask = (uint64_t)m.icap - 1;
    for (uint64_t s = h & mask;; s = (s + 1) & mask) {
        int64_t e = m.idx[s];
        if (e == -1) return -1;
        if (e >= 0 && m.ents[e].hash == h && lg_Map_Int_Int_eq(m.ents[e].key, key)) return e;
    }
}

/* Compacta las entradas vivas y reconstruye el índice con capacidad new_ecap. */
static inline void lg_Map_Int_Int_rebuild(lg_Map_Int_Int *m, int64_t new_ecap) {
    lg_Map_Int_Int_validate(m);
    if (new_ecap < 4 || new_ecap > INT64_MAX / 2) {
        lg_panic("capacidad de Map fuera de rango");
    }
    if ((uint64_t)new_ecap > SIZE_MAX / sizeof(lg_Map_Int_Int_ent)) {
        lg_panic("tamaño de entradas de Map fuera de rango");
    }
    int64_t icap = 8;
    int64_t needed = new_ecap * 2;
    while (icap < needed) {
        if (icap > INT64_MAX / 2) {
            lg_panic("indice de Map fuera de rango");
        }
        icap *= 2;
    }
    if ((uint64_t)icap > SIZE_MAX / sizeof(int64_t)) {
        lg_panic("tamaño del indice de Map fuera de rango");
    }
    lg_Map_Int_Int_ent *ne = (lg_Map_Int_Int_ent *)lg_try_alloc((size_t)new_ecap * sizeof(lg_Map_Int_Int_ent));
    if (ne == NULL) {
        lg_panic("sin memoria para Map");
    }
    int64_t *ni = (int64_t *)lg_try_alloc((size_t)icap * sizeof(int64_t));
    if (ni == NULL) {
        lg_runtime_free(ne);
        lg_panic("sin memoria para indice de Map");
    }
    for (int64_t i = 0; i < icap; i++) ni[i] = -1;
    uint64_t mask = (uint64_t)icap - 1;
    int64_t k = 0;
    for (int64_t i = 0; i < m->n; i++) {
        if (!m->ents[i].live) continue;
        ne[k] = m->ents[i];
        uint64_t s = ne[k].hash & mask;
        while (ni[s] != -1) s = (s + 1) & mask;
        ni[s] = k;
        k++;
    }
    lg_runtime_free(m->ents);
    lg_runtime_free(m->idx);
    m->ents = ne;
    m->idx = ni;
    m->n = k;
    m->ecap = new_ecap;
    m->icap = icap;
}

static inline lg_Map_Int_Int lg_Map_Int_Int_new_with_capacity(int64_t requested) {
    if (requested < 0 || requested > INT64_MAX / 2) {
        lg_panic("capacidad inicial de Map fuera de rango");
    }
    lg_Map_Int_Int m = lg_Map_Int_Int_new();
    if (requested > 0) {
        int64_t capacity = requested < 4 ? 4 : requested;
        lg_Map_Int_Int_rebuild(&m, capacity);
    }
    return m;
}

/* Inserta o reemplaza. Se queda con la clave y el valor (los consume). */
static inline void lg_Map_Int_Int_set(lg_Map_Int_Int *m, int64_t key, int64_t val) {
    lg_Map_Int_Int_validate(m);
    int64_t key_view = lg_Map_Int_Int_key_view(key);
    uint64_t h = lg_hash_mix(m->seed, lg_Map_Int_Int_hash(key_view));
    int64_t e = lg_Map_Int_Int_find(*m, key_view, h);
    if (e >= 0) {
        lg_Map_Int_Int_dropk(&key);
        lg_runtime_retire_id(&m->ents[e].value_id);
        lg_Map_Int_Int_dropv(&m->ents[e].val);
        m->ents[e].val = val;
        m->ents[e].value_id = lg_dynamic_id_next();
        return;
    }
    if (m->n == m->ecap) {
        if (m->len >= INT64_MAX / 2) {
            lg_panic("cantidad de entradas de Map fuera de rango");
        }
        int64_t ne = (m->len + 1) * 2;
        if (ne < 4) ne = 4;
        lg_Map_Int_Int_rebuild(m, ne);
    }
    if (m->len == INT64_MAX) {
        lg_panic("cantidad de entradas de Map fuera de rango");
    }
    int64_t i = m->n++;
    m->ents[i].key = key;
    m->ents[i].val = val;
    m->ents[i].hash = h;
    m->ents[i].key_id = lg_dynamic_id_next();
    m->ents[i].value_id = lg_dynamic_id_next();
    m->ents[i].live = 1;
    uint64_t mask = (uint64_t)m->icap - 1;
    uint64_t s = h & mask;
    while (m->idx[s] >= 0) s = (s + 1) & mask;
    m->idx[s] = i;
    m->len++;
}

static inline bool lg_Map_Int_Int_contains_key(lg_Map_Int_Int m, int64_t key) {
    return lg_Map_Int_Int_find(m, key, lg_hash_mix(m.seed, lg_Map_Int_Int_hash(key))) >= 0;
}

/* Puntero al valor; falla con un panic si la clave no existe. */
static inline int64_t *lg_Map_Int_Int_at(lg_Map_Int_Int m, int64_t key) {
    int64_t e = lg_Map_Int_Int_find(m, key, lg_hash_mix(m.seed, lg_Map_Int_Int_hash(key)));
    if (e < 0) lg_panic("clave no encontrada");
    return &m.ents[e].val;
}

/* Copia del valor (clon si tiene memoria propia). */
static inline lg_option_i64 lg_Map_Int_Int_get(lg_Map_Int_Int m, int64_t key) {
    lg_option_i64 r;
    memset(&r, 0, sizeof r);
    
    int64_t e = lg_Map_Int_Int_find(m, key, lg_hash_mix(m.seed, lg_Map_Int_Int_hash(key)));
    if (e >= 0) {
        r.is_some = true;
        r.value = lg_Map_Int_Int_clonev(m.ents[e].val);
    }
    return r;
}

/* Quita la clave y devuelve su valor (movido). */
static inline lg_option_i64 lg_Map_Int_Int_remove(lg_Map_Int_Int *m, int64_t key) {
    lg_option_i64 r;
    memset(&r, 0, sizeof r);
    
    uint64_t h = lg_hash_mix(m->seed, lg_Map_Int_Int_hash(key));
    int64_t e = lg_Map_Int_Int_find(*m, key, h);
    if (e >= 0) {
        uint64_t mask = (uint64_t)m->icap - 1;
        uint64_t s = h & mask;
        while (m->idx[s] != e) s = (s + 1) & mask;
        m->idx[s] = -2;
        r.is_some = true;
        r.value = m->ents[e].val;
        lg_runtime_retire_id(&m->ents[e].value_id);
        lg_runtime_retire_id(&m->ents[e].key_id);
        lg_Map_Int_Int_dropk(&m->ents[e].key);
        m->ents[e].live = 0;
        m->len--;
    }
    return r;
}

static inline lg_list_i64 lg_Map_Int_Int_keys(lg_Map_Int_Int m) {
    lg_Map_Int_Int_validate(&m);
    lg_list_i64 r = { 0, 0, 0, 0 };
    for (int64_t i = 0; i < m.n; i++) {
        if (m.ents[i].live) lg_list_i64_push(&r, lg_Map_Int_Int_clonek(m.ents[i].key));
    }
    return r;
}

static inline lg_list_i64 lg_Map_Int_Int_values(lg_Map_Int_Int m) {
lg_Map_Int_Int_validate(&m);
lg_list_i64 r = { 0 };
for (int64_t i = 0; i < m.n; i++) {
if (m.ents[i].live) lg_list_i64_push(&r, lg_Map_Int_Int_clonev(m.ents[i].val));
}
return r;
}


static inline void lg_Map_Int_Int_clear(lg_Map_Int_Int *m) {
    lg_Map_Int_Int_validate(m);
    for (int64_t i = m->n; i-- > 0;) {
        if (m->ents[i].live) {
            lg_runtime_retire_id(&m->ents[i].value_id);
            lg_Map_Int_Int_dropv(&m->ents[i].val);
            lg_runtime_retire_id(&m->ents[i].key_id);
            lg_Map_Int_Int_dropk(&m->ents[i].key);
            m->ents[i].live = 0;
        }
    }
    lg_runtime_release_map_storage(m->ents, m->idx);
    m->ents = 0;
    m->idx = 0;
    m->n = 0;
    m->ecap = 0;
    m->icap = 0;
    m->len = 0;
}

static inline void lg_drop_Map_Int_Int(lg_Map_Int_Int *v) {
    for (int64_t i = v->n; i-- > 0;) {
        if (v->ents[i].live) {
            lg_runtime_retire_id(&v->ents[i].value_id);
            lg_runtime_retire_id(&v->ents[i].key_id);
            v->ents[i].live = 0;
        }
    }
    lg_runtime_release_map_storage(v->ents, v->idx);
    v->ents = NULL; v->idx = NULL; v->n = 0; v->ecap = 0; v->icap = 0; v->len = 0;
}

static inline lg_Map_Int_Int lg_clone_Map_Int_Int(lg_Map_Int_Int v) {
    lg_Map_Int_Int r = lg_Map_Int_Int_new();
    for (int64_t i = 0; i < v.n; i++) {
        if (v.ents[i].live) lg_Map_Int_Int_set(&r, lg_Map_Int_Int_clonek(v.ents[i].key), lg_Map_Int_Int_clonev(v.ents[i].val));
    }
    return r;
}

typedef struct { lg_Map_Int_Int value; lg_owner_id owner; uint8_t active; } lg_owned_Map_Int_Int;
static inline void lg_owned_Map_Int_Int_validate(const lg_owned_Map_Int_Int *source) {
if (source == NULL || source->active > 1) lg_panic("estado de Map propietario invalido");
if (source->active) lg_Map_Int_Int_validate(&source->value);
else if (source->value.ents != NULL || source->value.idx != NULL || source->value.n != 0 || source->value.ecap != 0 || source->value.icap != 0 || source->value.len != 0 || source->value.seed != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic("Map inactivo conserva almacenamiento u OwnerId");
}
static inline lg_owned_Map_Int_Int lg_owned_Map_Int_Int_init(lg_Map_Int_Int value, uint32_t function, uint32_t index, uint32_t kind) {
lg_Map_Int_Int_validate(&value);
return (lg_owned_Map_Int_Int){ .value = value, .owner = { function, index, kind }, .active = 1 };
}
static inline lg_owned_Map_Int_Int lg_owned_Map_Int_Int_move(lg_owned_Map_Int_Int *source) {
lg_owned_Map_Int_Int_validate(source);
if (!source->active) lg_panic("transferencia de Map inactivo");
lg_owned_Map_Int_Int moved = *source;
*source = (lg_owned_Map_Int_Int){ 0 };
return moved;
}
static inline void lg_owned_Map_Int_Int_drop(lg_owned_Map_Int_Int *source) {
lg_owned_Map_Int_Int_validate(source);
if (source->active) {
lg_drop_Map_Int_Int(&source->value);
*source = (lg_owned_Map_Int_Int){ 0 };
}
}
typedef struct { bool is_some; lg_owned_str value; lg_owner_id owner; uint8_t active; } lg_option_Str;
static inline lg_str lg_Map_Str_Str_key_view(lg_owned_str key) { return lg_owned_str_borrow(&key); }
static inline uint64_t lg_Map_Str_Str_hash(lg_str key) { return lg_hash_str(key); }
static inline bool lg_Map_Str_Str_eq(lg_owned_str left, lg_str right) { return lg_str_eq(lg_owned_str_borrow(&left), right); }
static inline void lg_Map_Str_Str_dropk(lg_owned_str *key) { lg_owned_str_drop(key); }
static inline lg_owned_str lg_Map_Str_Str_clonek(lg_owned_str key) { return lg_owned_str_clone_dynamic(&key); }
static inline void lg_Map_Str_Str_dropv(lg_owned_str *value) { lg_owned_str_drop(value); }
static inline lg_owned_str lg_Map_Str_Str_clonev(lg_owned_str value) { return lg_owned_str_clone_dynamic(&value); }
/* Plantilla de Map[K, V] (tabla hash con orden de inserción).
 * El generador sustituye: lg_Map_Str_Str (tipo C del mapa), Map_Str_Str (nombre mangled), lg_owned_str, lg_owned_str,
 * lg_str (vista de K), lg_option_Str (Option[V]), lg_list_owned_str (List[K]) y @LV@ (List[V]).
 * Antes de este texto el generador define, para cada instancia:
 *   lg_Map_Str_Str_key_view(K), lg_Map_Str_Str_hash(KV), lg_Map_Str_Str_eq(K, KV), lg_Map_Str_Str_dropk(K*), lg_Map_Str_Str_clonek(K),
 *   lg_Map_Str_Str_dropv(V*), lg_Map_Str_Str_clonev(V)
 * (los de drop/clone quedan vacíos si el tipo no tiene memoria propia).
 *
 * Diseño: `ents` guarda las entradas en orden de inserción (las borradas
 * quedan marcadas con live=0) e `idx` es una tabla de direccionamiento abierto
 * (-1 vacía, -2 borrada, >=0 posición en `ents`). Siempre queda al menos la
 * mitad de `idx` libre, así que toda búsqueda termina. */
typedef struct { lg_owned_str key; lg_owned_str val; uint64_t hash; uint64_t key_id; uint64_t value_id; uint8_t live; } lg_Map_Str_Str_ent;
typedef struct {
    lg_Map_Str_Str_ent *ents;
    int64_t n;
    int64_t ecap;
    int64_t *idx;
    int64_t icap;
    int64_t len;
    uint64_t seed;
} lg_Map_Str_Str;

static inline lg_Map_Str_Str lg_Map_Str_Str_new(void) {
    lg_Map_Str_Str m = { 0, 0, 0, 0, 0, 0, lg_runtime_hash_seed() };
    return m;
}

static inline void lg_Map_Str_Str_validate(const lg_Map_Str_Str *m) {
    if (m == NULL || m->n < 0 || m->len < 0 || m->len > m->n
        || m->ecap < m->n || m->icap < 0) {
        lg_panic("estado Map invalido");
    }
    if ((m->ecap == 0) != (m->ents == NULL)
        || (m->ecap == 0 && (m->n != 0 || m->len != 0))) {
        lg_panic("buffer de entradas Map invalido");
    }
    if ((m->icap == 0) != (m->idx == NULL)
        || (m->icap != 0 && (m->icap < 8 || (m->icap & (m->icap - 1)) != 0))) {
        lg_panic("indice Map invalido");
    }
    if ((m->ecap == 0) != (m->icap == 0)) {
        lg_panic("capacidades Map inconsistentes");
    }
}

static inline int64_t lg_Map_Str_Str_find(lg_Map_Str_Str m, lg_str key, uint64_t h) {
    lg_Map_Str_Str_validate(&m);
    if (m.icap == 0) return -1;
    uint64_t mask = (uint64_t)m.icap - 1;
    for (uint64_t s = h & mask;; s = (s + 1) & mask) {
        int64_t e = m.idx[s];
        if (e == -1) return -1;
        if (e >= 0 && m.ents[e].hash == h && lg_Map_Str_Str_eq(m.ents[e].key, key)) return e;
    }
}

/* Compacta las entradas vivas y reconstruye el índice con capacidad new_ecap. */
static inline void lg_Map_Str_Str_rebuild(lg_Map_Str_Str *m, int64_t new_ecap) {
    lg_Map_Str_Str_validate(m);
    if (new_ecap < 4 || new_ecap > INT64_MAX / 2) {
        lg_panic("capacidad de Map fuera de rango");
    }
    if ((uint64_t)new_ecap > SIZE_MAX / sizeof(lg_Map_Str_Str_ent)) {
        lg_panic("tamaño de entradas de Map fuera de rango");
    }
    int64_t icap = 8;
    int64_t needed = new_ecap * 2;
    while (icap < needed) {
        if (icap > INT64_MAX / 2) {
            lg_panic("indice de Map fuera de rango");
        }
        icap *= 2;
    }
    if ((uint64_t)icap > SIZE_MAX / sizeof(int64_t)) {
        lg_panic("tamaño del indice de Map fuera de rango");
    }
    lg_Map_Str_Str_ent *ne = (lg_Map_Str_Str_ent *)lg_try_alloc((size_t)new_ecap * sizeof(lg_Map_Str_Str_ent));
    if (ne == NULL) {
        lg_panic("sin memoria para Map");
    }
    int64_t *ni = (int64_t *)lg_try_alloc((size_t)icap * sizeof(int64_t));
    if (ni == NULL) {
        lg_runtime_free(ne);
        lg_panic("sin memoria para indice de Map");
    }
    for (int64_t i = 0; i < icap; i++) ni[i] = -1;
    uint64_t mask = (uint64_t)icap - 1;
    int64_t k = 0;
    for (int64_t i = 0; i < m->n; i++) {
        if (!m->ents[i].live) continue;
        ne[k] = m->ents[i];
        uint64_t s = ne[k].hash & mask;
        while (ni[s] != -1) s = (s + 1) & mask;
        ni[s] = k;
        k++;
    }
    lg_runtime_free(m->ents);
    lg_runtime_free(m->idx);
    m->ents = ne;
    m->idx = ni;
    m->n = k;
    m->ecap = new_ecap;
    m->icap = icap;
}

static inline lg_Map_Str_Str lg_Map_Str_Str_new_with_capacity(int64_t requested) {
    if (requested < 0 || requested > INT64_MAX / 2) {
        lg_panic("capacidad inicial de Map fuera de rango");
    }
    lg_Map_Str_Str m = lg_Map_Str_Str_new();
    if (requested > 0) {
        int64_t capacity = requested < 4 ? 4 : requested;
        lg_Map_Str_Str_rebuild(&m, capacity);
    }
    return m;
}

/* Inserta o reemplaza. Se queda con la clave y el valor (los consume). */
static inline void lg_Map_Str_Str_set(lg_Map_Str_Str *m, lg_owned_str key, lg_owned_str val) {
    lg_Map_Str_Str_validate(m);
    lg_str key_view = lg_Map_Str_Str_key_view(key);
    uint64_t h = lg_hash_mix(m->seed, lg_Map_Str_Str_hash(key_view));
    int64_t e = lg_Map_Str_Str_find(*m, key_view, h);
    if (e >= 0) {
        lg_Map_Str_Str_dropk(&key);
        lg_runtime_retire_id(&m->ents[e].value_id);
        lg_Map_Str_Str_dropv(&m->ents[e].val);
        m->ents[e].val = val;
        m->ents[e].value_id = lg_dynamic_id_next();
        return;
    }
    if (m->n == m->ecap) {
        if (m->len >= INT64_MAX / 2) {
            lg_panic("cantidad de entradas de Map fuera de rango");
        }
        int64_t ne = (m->len + 1) * 2;
        if (ne < 4) ne = 4;
        lg_Map_Str_Str_rebuild(m, ne);
    }
    if (m->len == INT64_MAX) {
        lg_panic("cantidad de entradas de Map fuera de rango");
    }
    int64_t i = m->n++;
    m->ents[i].key = key;
    m->ents[i].val = val;
    m->ents[i].hash = h;
    m->ents[i].key_id = lg_dynamic_id_next();
    m->ents[i].value_id = lg_dynamic_id_next();
    m->ents[i].live = 1;
    uint64_t mask = (uint64_t)m->icap - 1;
    uint64_t s = h & mask;
    while (m->idx[s] >= 0) s = (s + 1) & mask;
    m->idx[s] = i;
    m->len++;
}

static inline bool lg_Map_Str_Str_contains_key(lg_Map_Str_Str m, lg_str key) {
    return lg_Map_Str_Str_find(m, key, lg_hash_mix(m.seed, lg_Map_Str_Str_hash(key))) >= 0;
}

/* Puntero al valor; falla con un panic si la clave no existe. */
static inline lg_owned_str *lg_Map_Str_Str_at(lg_Map_Str_Str m, lg_str key) {
    int64_t e = lg_Map_Str_Str_find(m, key, lg_hash_mix(m.seed, lg_Map_Str_Str_hash(key)));
    if (e < 0) lg_panic("clave no encontrada");
    return &m.ents[e].val;
}

/* Copia del valor (clon si tiene memoria propia). */
static inline lg_option_Str lg_Map_Str_Str_get(lg_Map_Str_Str m, lg_str key) {
    lg_option_Str r;
    memset(&r, 0, sizeof r);
    r.active = 1;
    int64_t e = lg_Map_Str_Str_find(m, key, lg_hash_mix(m.seed, lg_Map_Str_Str_hash(key)));
    if (e >= 0) {
        r.is_some = true;
        r.value = lg_Map_Str_Str_clonev(m.ents[e].val);
    }
    return r;
}

/* Quita la clave y devuelve su valor (movido). */
static inline lg_option_Str lg_Map_Str_Str_remove(lg_Map_Str_Str *m, lg_str key) {
    lg_option_Str r;
    memset(&r, 0, sizeof r);
    r.active = 1;
    uint64_t h = lg_hash_mix(m->seed, lg_Map_Str_Str_hash(key));
    int64_t e = lg_Map_Str_Str_find(*m, key, h);
    if (e >= 0) {
        uint64_t mask = (uint64_t)m->icap - 1;
        uint64_t s = h & mask;
        while (m->idx[s] != e) s = (s + 1) & mask;
        m->idx[s] = -2;
        r.is_some = true;
        r.value = m->ents[e].val;
        lg_runtime_retire_id(&m->ents[e].value_id);
        lg_runtime_retire_id(&m->ents[e].key_id);
        lg_Map_Str_Str_dropk(&m->ents[e].key);
        m->ents[e].live = 0;
        m->len--;
    }
    return r;
}

static inline lg_list_owned_str lg_Map_Str_Str_keys(lg_Map_Str_Str m) {
    lg_Map_Str_Str_validate(&m);
    lg_list_owned_str r = { 0, 0, 0, 0 };
    for (int64_t i = 0; i < m.n; i++) {
        if (m.ents[i].live) lg_list_owned_str_push(&r, lg_Map_Str_Str_clonek(m.ents[i].key));
    }
    return r;
}

static inline lg_list_owned_str lg_Map_Str_Str_values(lg_Map_Str_Str m) {
lg_Map_Str_Str_validate(&m);
lg_list_owned_str r = { 0 };
for (int64_t i = 0; i < m.n; i++) {
if (m.ents[i].live) lg_list_owned_str_push(&r, lg_Map_Str_Str_clonev(m.ents[i].val));
}
return r;
}


static inline void lg_Map_Str_Str_clear(lg_Map_Str_Str *m) {
    lg_Map_Str_Str_validate(m);
    for (int64_t i = m->n; i-- > 0;) {
        if (m->ents[i].live) {
            lg_runtime_retire_id(&m->ents[i].value_id);
            lg_Map_Str_Str_dropv(&m->ents[i].val);
            lg_runtime_retire_id(&m->ents[i].key_id);
            lg_Map_Str_Str_dropk(&m->ents[i].key);
            m->ents[i].live = 0;
        }
    }
    lg_runtime_release_map_storage(m->ents, m->idx);
    m->ents = 0;
    m->idx = 0;
    m->n = 0;
    m->ecap = 0;
    m->icap = 0;
    m->len = 0;
}

static inline void lg_drop_Map_Str_Str(lg_Map_Str_Str *v) {
    for (int64_t i = v->n; i-- > 0;) {
        if (v->ents[i].live) {
            lg_runtime_retire_id(&v->ents[i].value_id);
            lg_owned_str_drop(&v->ents[i].val);
            lg_runtime_retire_id(&v->ents[i].key_id);
            lg_owned_str_drop(&v->ents[i].key);
            v->ents[i].live = 0;
        }
    }
    lg_runtime_release_map_storage(v->ents, v->idx);
    v->ents = NULL; v->idx = NULL; v->n = 0; v->ecap = 0; v->icap = 0; v->len = 0;
}

static inline lg_Map_Str_Str lg_clone_Map_Str_Str(lg_Map_Str_Str v) {
    lg_Map_Str_Str r = lg_Map_Str_Str_new();
    for (int64_t i = 0; i < v.n; i++) {
        if (v.ents[i].live) lg_Map_Str_Str_set(&r, lg_Map_Str_Str_clonek(v.ents[i].key), lg_Map_Str_Str_clonev(v.ents[i].val));
    }
    return r;
}

typedef struct { lg_Map_Str_Str value; lg_owner_id owner; uint8_t active; } lg_owned_Map_Str_Str;
static inline void lg_owned_Map_Str_Str_validate(const lg_owned_Map_Str_Str *source) {
if (source == NULL || source->active > 1) lg_panic("estado de Map propietario invalido");
if (source->active) lg_Map_Str_Str_validate(&source->value);
else if (source->value.ents != NULL || source->value.idx != NULL || source->value.n != 0 || source->value.ecap != 0 || source->value.icap != 0 || source->value.len != 0 || source->value.seed != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic("Map inactivo conserva almacenamiento u OwnerId");
}
static inline lg_owned_Map_Str_Str lg_owned_Map_Str_Str_init(lg_Map_Str_Str value, uint32_t function, uint32_t index, uint32_t kind) {
lg_Map_Str_Str_validate(&value);
return (lg_owned_Map_Str_Str){ .value = value, .owner = { function, index, kind }, .active = 1 };
}
static inline lg_owned_Map_Str_Str lg_owned_Map_Str_Str_move(lg_owned_Map_Str_Str *source) {
lg_owned_Map_Str_Str_validate(source);
if (!source->active) lg_panic("transferencia de Map inactivo");
lg_owned_Map_Str_Str moved = *source;
*source = (lg_owned_Map_Str_Str){ 0 };
return moved;
}
static inline void lg_owned_Map_Str_Str_drop(lg_owned_Map_Str_Str *source) {
lg_owned_Map_Str_Str_validate(source);
if (source->active) {
lg_drop_Map_Str_Str(&source->value);
*source = (lg_owned_Map_Str_Str){ 0 };
}
}
static inline lg_option_Str lg_option_Str_move(lg_option_Str *source) {
if (source == NULL || source->active != 1) lg_panic("transferencia de Option inactivo");
lg_option_Str moved = *source;
*source = (lg_option_Str){ 0 };
return moved;
}
static inline void lg_drop_Option_Str(lg_option_Str *source) {
if (source == NULL || source->active > 1) lg_panic("estado Option invalido");
if (source->active) {
if (source->is_some) lg_owned_str_drop(&source->value);
*source = (lg_option_Str){ 0 };
}
}
static inline lg_owned_str lg_option_Str_unwrap(lg_option_Str *source) {
if (source == NULL || source->active != 1 || !source->is_some) lg_panic("unwrap de Option vacía");
lg_owned_str result = lg_owned_str_move(&source->value);
source->is_some = false;
return result;
}
static inline void lg_drop_Caja_Int(lg_Caja_Int *value);
static inline void lg_drop_Caja_Str(lg_Caja_Str *value);
static inline void lg_drop_Request(lg_Request *value);
static inline void lg_drop_Caja_Int(lg_Caja_Int *value) {
    if (value == NULL) return;
    lg_Caja_Int remaining = *value;
    memset(value, 0, sizeof(*value));
}
static inline void lg_drop_Caja_Str(lg_Caja_Str *value) {
    lg_owned_str_drop(&value->f_valor);
}
static inline void lg_drop_Request(lg_Request *value) {
    if (value == NULL) return;
    lg_Request remaining = *value;
    memset(value, 0, sizeof(*value));
    lg_owned_str_drop(&remaining.f_headers);
    lg_owned_str_drop(&remaining.f_body);
    lg_owned_str_drop(&remaining.f_path);
    lg_owned_str_drop(&remaining.f_method);
}
int main(void);
int64_t vega_identidad__Int(int64_t local_0);
lg_owned_str vega_identidad__Str(lg_owned_str local_0);

int main(void) {
    lg_owned_list_i64 local_0 = {0};
    lg_owned_list_i64 local_1 = {0};
    int64_t local_2 = 0;
    lg_owned_str local_3 = {0};
    lg_owned_str local_4 = {0};
    int64_t local_5 = 0;
    lg_owned_str local_6 = {0};
    lg_owned_str local_7 = {0};
    int64_t local_8 = 0;
    lg_owned_str local_9 = {0};
    lg_owned_str local_10 = {0};
    lg_owned_Map_Int_Int local_11 = {0};
    lg_owned_Map_Int_Int local_12 = {0};
    int64_t local_13 = 0;
    lg_owned_str local_14 = {0};
    lg_owned_str local_15 = {0};
    lg_owned_str local_16 = {0};
    lg_owned_str local_17 = {0};
    int64_t local_18 = 0;
    lg_owned_str local_19 = {0};
    lg_owned_str local_20 = {0};
    lg_owned_str local_21 = {0};
    lg_owned_str local_22 = {0};
    lg_Caja_Int local_23 = {0};
    lg_Caja_Int local_24 = {0};
    lg_owned_str local_25 = {0};
    lg_owned_str local_26 = {0};
    lg_owned_str local_27 = {0};
    lg_owned_str local_28 = {0};
    lg_Caja_Str local_29 = {0};
    lg_Caja_Str local_30 = {0};
    lg_owned_str local_31 = {0};
    lg_owned_list_owned_str local_32 = {0};
    lg_owned_list_owned_str local_33 = {0};
    int64_t local_34 = 0;
    lg_owned_str local_35 = {0};
    lg_owned_str local_36 = {0};
    lg_owned_str local_37 = {0};
    lg_owned_str local_38 = {0};
    lg_owned_str local_39 = {0};
    lg_owned_Map_Str_Str local_40 = {0};
    lg_owned_Map_Str_Str local_41 = {0};
    int64_t local_42 = 0;
    lg_owned_str local_43 = {0};
    lg_owned_str local_44 = {0};
    lg_owned_str local_45 = {0};
    lg_owned_str local_46 = {0};
    lg_owned_str local_47 = {0};
    lg_owned_str local_48 = {0};
    lg_owned_str local_49 = {0};
    lg_owned_str local_50 = {0};
    lg_owned_list_i64 ssa_0 = {0};
    int64_t ssa_1 = 0;
    int64_t ssa_2 = 0;
    int64_t ssa_3 = 0;
    bool ssa_4 = false;
    lg_owned_list_i64 ssa_5 = {0};
    int64_t ssa_6 = 0;
    lg_unit ssa_7 = (lg_unit)0; (void)ssa_7;
    int64_t ssa_8 = 0;
    int64_t ssa_9 = 0;
    int64_t ssa_10 = 0;
    lg_owned_list_i64 ssa_11 = {0};
    int64_t ssa_12 = 0;
    int64_t ssa_13 = 0;
    bool ssa_14 = false;
    lg_unit ssa_16 = (lg_unit)0; (void)ssa_16;
    lg_unit ssa_18 = (lg_unit)0; (void)ssa_18;
    lg_owned_list_i64 ssa_19 = {0};
    int64_t ssa_20 = 0;
    lg_option_i64 ssa_21 = {0};
    int64_t ssa_22 = 0;
    lg_unit ssa_24 = (lg_unit)0; (void)ssa_24;
    lg_unit ssa_26 = (lg_unit)0; (void)ssa_26;
    lg_owned_list_i64 ssa_27 = {0};
    int64_t ssa_28 = 0;
    lg_option_i64 ssa_29 = {0};
    int64_t ssa_30 = 0;
    lg_unit ssa_32 = (lg_unit)0; (void)ssa_32;
    lg_unit ssa_34 = (lg_unit)0; (void)ssa_34;
    lg_owned_Map_Int_Int ssa_35 = {0};
    int64_t ssa_36 = 0;
    int64_t ssa_37 = 0;
    int64_t ssa_38 = 0;
    bool ssa_39 = false;
    lg_owned_Map_Int_Int ssa_40 = {0};
    int64_t ssa_41 = 0;
    int64_t ssa_42 = 0;
    int64_t ssa_43 = 0;
    int64_t ssa_44 = 0;
    lg_unit ssa_45 = (lg_unit)0; (void)ssa_45;
    int64_t ssa_46 = 0;
    int64_t ssa_47 = 0;
    int64_t ssa_48 = 0;
    lg_owned_Map_Int_Int ssa_49 = {0};
    int64_t ssa_50 = 0;
    int64_t ssa_51 = 0;
    bool ssa_52 = false;
    lg_unit ssa_54 = (lg_unit)0; (void)ssa_54;
    lg_unit ssa_56 = (lg_unit)0; (void)ssa_56;
    lg_owned_Map_Int_Int ssa_57 = {0};
    int64_t ssa_58 = 0;
    bool ssa_59 = false;
    bool ssa_60 = false;
    lg_unit ssa_62 = (lg_unit)0; (void)ssa_62;
    lg_unit ssa_64 = (lg_unit)0; (void)ssa_64;
    lg_owned_Map_Int_Int ssa_65 = {0};
    int64_t ssa_66 = 0;
    lg_option_i64 ssa_67 = {0};
    int64_t ssa_68 = 0;
    lg_unit ssa_70 = (lg_unit)0; (void)ssa_70;
    lg_unit ssa_72 = (lg_unit)0; (void)ssa_72;
    lg_owned_Map_Int_Int ssa_73 = {0};
    lg_unit ssa_74 = (lg_unit)0; (void)ssa_74;
    lg_owned_Map_Int_Int ssa_75 = {0};
    int64_t ssa_76 = 0;
    int64_t ssa_77 = 0;
    bool ssa_78 = false;
    lg_unit ssa_80 = (lg_unit)0; (void)ssa_80;
    lg_unit ssa_82 = (lg_unit)0; (void)ssa_82;
    int64_t ssa_83 = 0;
    int64_t ssa_84 = 0;
    lg_Caja_Int ssa_85 = {0};
    lg_str joined_88 = {0};
    lg_Caja_Str ssa_90 = {0};
    lg_Caja_Int ssa_91 = {0};
    int64_t ssa_92 = 0;
    lg_unit ssa_94 = (lg_unit)0; (void)ssa_94;
    lg_Caja_Str ssa_95 = {0};
    lg_owned_str ssa_96 = {0};
    lg_unit ssa_97 = (lg_unit)0; (void)ssa_97;
    lg_owned_list_owned_str ssa_98 = {0};
    int64_t ssa_99 = 0;
    int64_t ssa_100 = 0;
    int64_t ssa_101 = 0;
    bool ssa_102 = false;
    lg_owned_list_owned_str ssa_103 = {0};
    int64_t ssa_105 = 0;
    lg_str joined_107 = {0};
    lg_unit ssa_108 = (lg_unit)0; (void)ssa_108;
    int64_t ssa_109 = 0;
    int64_t ssa_110 = 0;
    int64_t ssa_111 = 0;
    lg_owned_list_owned_str ssa_112 = {0};
    int64_t ssa_113 = 0;
    int64_t ssa_114 = 0;
    bool ssa_115 = false;
    lg_unit ssa_117 = (lg_unit)0; (void)ssa_117;
    lg_unit ssa_119 = (lg_unit)0; (void)ssa_119;
    lg_owned_Map_Str_Str ssa_120 = {0};
    int64_t ssa_121 = 0;
    int64_t ssa_122 = 0;
    int64_t ssa_123 = 0;
    bool ssa_124 = false;
    lg_owned_Map_Str_Str ssa_125 = {0};
    int64_t ssa_127 = 0;
    lg_str joined_129 = {0};
    int64_t ssa_131 = 0;
    lg_str joined_133 = {0};
    lg_unit ssa_134 = (lg_unit)0; (void)ssa_134;
    int64_t ssa_135 = 0;
    int64_t ssa_136 = 0;
    int64_t ssa_137 = 0;
    lg_owned_Map_Str_Str ssa_138 = {0};
    int64_t ssa_139 = 0;
    int64_t ssa_140 = 0;
    bool ssa_141 = false;
    lg_unit ssa_143 = (lg_unit)0; (void)ssa_143;
    lg_unit ssa_145 = (lg_unit)0; (void)ssa_145;
    lg_owned_Map_Str_Str ssa_146 = {0};
    lg_unit ssa_147 = (lg_unit)0; (void)ssa_147;
    lg_owned_list_owned_str ssa_148 = {0};
    lg_unit ssa_149 = (lg_unit)0; (void)ssa_149;
    goto vega_block_0;
vega_block_0: ;
    local_0 = lg_owned_list_i64_init(lg_list_i64_new(INT64_C(0)), 0u, 0u, 1u);
    lg_owned_list_i64 transfer_0 = lg_owned_list_i64_move(&local_0);
    local_1 = lg_owned_list_i64_move(&transfer_0);
    ssa_1 = INT64_C(0);
    local_2 = ssa_1;
    goto vega_block_1;
vega_block_1: ;
    ssa_2 = local_2;
    ssa_3 = INT64_C(50000);
    ssa_4 = ssa_2 < ssa_3;
    if (ssa_4) goto vega_block_2; else goto vega_block_3;
vega_block_2: ;
    ssa_6 = local_2;
    lg_list_i64_push(lg_owned_list_i64_mut(&local_1), ssa_6);
    ssa_8 = local_2;
    ssa_9 = INT64_C(1);
    if (__builtin_add_overflow(ssa_8, ssa_9, &ssa_10)) lg_panic("desbordamiento aritmetico Int");
    local_2 = ssa_10;
    goto vega_block_1;
vega_block_3: ;
    ssa_12 = lg_owned_list_i64_borrow(&local_1).len;
    ssa_13 = INT64_C(50000);
    ssa_14 = ssa_12 != ssa_13;
    if (ssa_14) goto vega_block_5; else goto vega_block_6;
vega_block_4: ;
    ssa_20 = INT64_C(0);
    ssa_21 = lg_list_i64_get(lg_owned_list_i64_borrow(&local_1), ssa_20);
    if (ssa_21.is_some) { local_5 = ssa_21.value; goto vega_block_8; }
    if (!ssa_21.is_some) goto vega_block_9;
    goto vega_block_10;
vega_block_5: ;
    local_3 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\154\157\156\147\151\164\165\144\040\144\145\040\154\151\163\164\141", 24), 0u, 1u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_3));
    lg_owned_str_drop(&local_3);
    goto vega_block_4;
vega_block_6: ;
    local_4 = lg_owned_str_init(lg_lit("\154\151\163\164\141\072\040\065\060\060\060\060", 12), 0u, 2u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_4));
    lg_owned_str_drop(&local_4);
    goto vega_block_4;
vega_block_7: ;
    ssa_28 = INT64_C(49999);
    ssa_29 = lg_list_i64_get(lg_owned_list_i64_borrow(&local_1), ssa_28);
    if (ssa_29.is_some) { local_8 = ssa_29.value; goto vega_block_12; }
    if (!ssa_29.is_some) goto vega_block_13;
    goto vega_block_14;
vega_block_8: ;
    ssa_22 = local_5;
    local_6 = lg_owned_str_init(lg_int_to_str(ssa_22), 0u, 3u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_6));
    lg_owned_str_drop(&local_6);
    goto vega_block_7;
vega_block_9: ;
    local_7 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\160\162\151\155\145\162\040\145\154\145\155\145\156\164\157", 22), 0u, 4u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_7));
    lg_owned_str_drop(&local_7);
    goto vega_block_7;
vega_block_10: ;
    lg_owned_list_i64_drop(&local_1);
    lg_owned_list_i64_drop(&local_0);
    __builtin_unreachable();
vega_block_11: ;
    local_11 = lg_owned_Map_Int_Int_init(lg_Map_Int_Int_new_with_capacity(INT64_C(0)), 0u, 7u, 1u);
    lg_owned_Map_Int_Int transfer_1 = lg_owned_Map_Int_Int_move(&local_11);
    local_12 = lg_owned_Map_Int_Int_move(&transfer_1);
    ssa_36 = INT64_C(0);
    local_13 = ssa_36;
    goto vega_block_15;
vega_block_12: ;
    ssa_30 = local_8;
    local_9 = lg_owned_str_init(lg_int_to_str(ssa_30), 0u, 5u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_9));
    lg_owned_str_drop(&local_9);
    goto vega_block_11;
vega_block_13: ;
    local_10 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\165\154\164\151\155\157\040\145\154\145\155\145\156\164\157", 22), 0u, 6u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_10));
    lg_owned_str_drop(&local_10);
    goto vega_block_11;
vega_block_14: ;
    lg_owned_list_i64_drop(&local_1);
    lg_owned_list_i64_drop(&local_0);
    __builtin_unreachable();
vega_block_15: ;
    ssa_37 = local_13;
    ssa_38 = INT64_C(20000);
    ssa_39 = ssa_37 < ssa_38;
    if (ssa_39) goto vega_block_16; else goto vega_block_17;
vega_block_16: ;
    ssa_41 = local_13;
    ssa_42 = local_13;
    ssa_43 = INT64_C(3);
    if (__builtin_mul_overflow(ssa_42, ssa_43, &ssa_44)) lg_panic("desbordamiento aritmetico Int");
    lg_Map_Int_Int_set(&local_12.value, ssa_41, ssa_44);
    ssa_46 = local_13;
    ssa_47 = INT64_C(1);
    if (__builtin_add_overflow(ssa_46, ssa_47, &ssa_48)) lg_panic("desbordamiento aritmetico Int");
    local_13 = ssa_48;
    goto vega_block_15;
vega_block_17: ;
    ssa_50 = local_12.value.len;
    ssa_51 = INT64_C(20000);
    ssa_52 = ssa_50 != ssa_51;
    if (ssa_52) goto vega_block_19; else goto vega_block_20;
vega_block_18: ;
    ssa_58 = INT64_C(19999);
    ssa_59 = lg_Map_Int_Int_contains_key(local_12.value, ssa_58);
    ssa_60 = !ssa_59;
    if (ssa_60) goto vega_block_22; else goto vega_block_23;
vega_block_19: ;
    local_14 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\154\157\156\147\151\164\165\144\040\144\145\040\155\141\160\141", 23), 0u, 8u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_14));
    lg_owned_str_drop(&local_14);
    goto vega_block_18;
vega_block_20: ;
    local_15 = lg_owned_str_init(lg_lit("\155\141\160\141\072\040\062\060\060\060\060", 11), 0u, 9u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_15));
    lg_owned_str_drop(&local_15);
    goto vega_block_18;
vega_block_21: ;
    ssa_66 = INT64_C(10000);
    ssa_67 = lg_Map_Int_Int_get(local_12.value, ssa_66);
    if (ssa_67.is_some) { local_18 = ssa_67.value; goto vega_block_25; }
    if (!ssa_67.is_some) goto vega_block_26;
    goto vega_block_27;
vega_block_22: ;
    local_16 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\143\154\141\166\145\040\146\151\156\141\154", 18), 0u, 10u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_16));
    lg_owned_str_drop(&local_16);
    goto vega_block_21;
vega_block_23: ;
    local_17 = lg_owned_str_init(lg_lit("\143\154\141\166\145\040\146\151\156\141\154\040\143\157\162\162\145\143\164\141", 20), 0u, 11u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_17));
    lg_owned_str_drop(&local_17);
    goto vega_block_21;
vega_block_24: ;
    lg_Map_Int_Int_clear(&local_12.value);
    ssa_76 = local_12.value.len;
    ssa_77 = INT64_C(0);
    ssa_78 = ssa_76 != ssa_77;
    if (ssa_78) goto vega_block_29; else goto vega_block_30;
vega_block_25: ;
    ssa_68 = local_18;
    local_19 = lg_owned_str_init(lg_int_to_str(ssa_68), 0u, 12u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_19));
    lg_owned_str_drop(&local_19);
    goto vega_block_24;
vega_block_26: ;
    local_20 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\166\141\154\157\162\040\141\165\163\145\156\164\145", 20), 0u, 13u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_20));
    lg_owned_str_drop(&local_20);
    goto vega_block_24;
vega_block_27: ;
    lg_owned_Map_Int_Int_drop(&local_12);
    lg_owned_Map_Int_Int_drop(&local_11);
    lg_owned_list_i64_drop(&local_1);
    lg_owned_list_i64_drop(&local_0);
    __builtin_unreachable();
vega_block_28: ;
    ssa_83 = INT64_C(123);
    ssa_84 = vega_identidad__Int(ssa_83);
    local_23 = (lg_Caja_Int){ .f_valor = ssa_84 };
    lg_Caja_Int transfer_2 = lg_move_Caja_Int(&local_23);
    local_24 = lg_move_Caja_Int(&transfer_2);
    local_25 = lg_owned_str_init(lg_lit("\166\145\147\141", 4), 0u, 17u, 1u);
    local_26 = lg_owned_str_init(lg_lit("\040\163\145\147\165\162\157", 7), 0u, 18u, 1u);
    if (!lg_try_str_concat(lg_owned_str_borrow(&local_25), lg_owned_str_borrow(&local_26), &joined_88)) lg_panic("fallo al concatenar String");
    local_27 = lg_owned_str_init(joined_88, 0u, 19u, 1u);
    if (!local_27.active) lg_panic("Resource SSA MoveOwner: slot local_27 inactivo");
    local_28 = vega_identidad__Str(lg_owned_str_move(&local_27));
    if (!local_28.active) lg_panic("Resource SSA MoveOwner: slot local_28 inactivo");
    local_29 = (lg_Caja_Str){ .f_valor = lg_owned_str_move(&local_28) };
    lg_owned_str_drop(&local_28);
    lg_owned_str_drop(&local_27);
    lg_owned_str_drop(&local_26);
    lg_owned_str_drop(&local_25);
    lg_Caja_Str transfer_3 = lg_move_Caja_Str(&local_29);
    local_30 = lg_move_Caja_Str(&transfer_3);
    ssa_92 = local_24.f_valor;
    local_31 = lg_owned_str_init(lg_int_to_str(ssa_92), 0u, 22u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_31));
    lg_owned_str_drop(&local_31);
    lg_print_str(lg_owned_str_borrow(&local_30.f_valor));
    local_32 = lg_owned_list_owned_str_init(lg_list_owned_str_new(INT64_C(0)), 0u, 24u, 1u);
    lg_owned_list_owned_str transfer_4 = lg_owned_list_owned_str_move(&local_32);
    local_33 = lg_owned_list_owned_str_move(&transfer_4);
    ssa_99 = INT64_C(0);
    local_34 = ssa_99;
    goto vega_block_31;
vega_block_29: ;
    local_21 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\143\154\145\141\162", 12), 0u, 14u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_21));
    lg_owned_str_drop(&local_21);
    goto vega_block_28;
vega_block_30: ;
    local_22 = lg_owned_str_init(lg_lit("\154\151\155\160\151\145\172\141\040\143\157\162\162\145\143\164\141", 17), 0u, 15u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_22));
    lg_owned_str_drop(&local_22);
    goto vega_block_28;
vega_block_31: ;
    ssa_100 = local_34;
    ssa_101 = INT64_C(1000);
    ssa_102 = ssa_100 < ssa_101;
    if (ssa_102) goto vega_block_32; else goto vega_block_33;
vega_block_32: ;
    ssa_105 = local_34;
    local_36 = lg_owned_str_init(lg_int_to_str(ssa_105), 0u, 26u, 1u);
    local_35 = lg_owned_str_init(lg_lit("\164\145\170\164\157\040", 6), 0u, 25u, 1u);
    if (!lg_try_str_concat(lg_owned_str_borrow(&local_35), lg_owned_str_borrow(&local_36), &joined_107)) lg_panic("fallo al concatenar String");
    local_37 = lg_owned_str_init(joined_107, 0u, 27u, 1u);
    if (!local_37.active) lg_panic("Resource SSA MoveOwner: slot local_37 inactivo");
    lg_list_owned_str_push(lg_owned_list_owned_str_mut(&local_33), lg_owned_str_move(&local_37));
    lg_owned_str_drop(&local_37);
    lg_owned_str_drop(&local_36);
    lg_owned_str_drop(&local_35);
    ssa_109 = local_34;
    ssa_110 = INT64_C(1);
    if (__builtin_add_overflow(ssa_109, ssa_110, &ssa_111)) lg_panic("desbordamiento aritmetico Int");
    local_34 = ssa_111;
    goto vega_block_31;
vega_block_33: ;
    ssa_113 = lg_owned_list_owned_str_borrow(&local_33).len;
    ssa_114 = INT64_C(1000);
    ssa_115 = ssa_113 != ssa_114;
    if (ssa_115) goto vega_block_35; else goto vega_block_36;
vega_block_34: ;
    local_40 = lg_owned_Map_Str_Str_init(lg_Map_Str_Str_new_with_capacity(INT64_C(0)), 0u, 30u, 1u);
    lg_owned_Map_Str_Str transfer_5 = lg_owned_Map_Str_Str_move(&local_40);
    local_41 = lg_owned_Map_Str_Str_move(&transfer_5);
    ssa_121 = INT64_C(0);
    local_42 = ssa_121;
    goto vega_block_37;
vega_block_35: ;
    local_38 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\154\151\163\164\141\040\144\145\040\164\145\170\164\157\163", 22), 0u, 28u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_38));
    lg_owned_str_drop(&local_38);
    goto vega_block_34;
vega_block_36: ;
    local_39 = lg_owned_str_init(lg_lit("\154\151\163\164\141\040\144\145\040\164\145\170\164\157\163\072\040\061\060\060\060", 21), 0u, 29u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_39));
    lg_owned_str_drop(&local_39);
    goto vega_block_34;
vega_block_37: ;
    ssa_122 = local_42;
    ssa_123 = INT64_C(1000);
    ssa_124 = ssa_122 < ssa_123;
    if (ssa_124) goto vega_block_38; else goto vega_block_39;
vega_block_38: ;
    ssa_127 = local_42;
    local_44 = lg_owned_str_init(lg_int_to_str(ssa_127), 0u, 32u, 1u);
    ssa_131 = local_42;
    local_47 = lg_owned_str_init(lg_int_to_str(ssa_131), 0u, 35u, 1u);
    local_43 = lg_owned_str_init(lg_lit("\143\154\141\166\145\040", 6), 0u, 31u, 1u);
    local_46 = lg_owned_str_init(lg_lit("\166\141\154\157\162\040", 6), 0u, 34u, 1u);
    if (!lg_try_str_concat(lg_owned_str_borrow(&local_43), lg_owned_str_borrow(&local_44), &joined_129)) lg_panic("fallo al concatenar String");
    local_45 = lg_owned_str_init(joined_129, 0u, 33u, 1u);
    if (!local_45.active) lg_panic("Resource SSA MoveOwner: slot local_45 inactivo");
    if (!lg_try_str_concat(lg_owned_str_borrow(&local_46), lg_owned_str_borrow(&local_47), &joined_133)) lg_panic("fallo al concatenar String");
    local_48 = lg_owned_str_init(joined_133, 0u, 36u, 1u);
    if (!local_48.active) lg_panic("Resource SSA MoveOwner: slot local_48 inactivo");
    lg_Map_Str_Str_set(&local_41.value, lg_owned_str_move(&local_45), lg_owned_str_move(&local_48));
    lg_owned_str_drop(&local_48);
    lg_owned_str_drop(&local_47);
    lg_owned_str_drop(&local_46);
    lg_owned_str_drop(&local_45);
    lg_owned_str_drop(&local_44);
    lg_owned_str_drop(&local_43);
    ssa_135 = local_42;
    ssa_136 = INT64_C(1);
    if (__builtin_add_overflow(ssa_135, ssa_136, &ssa_137)) lg_panic("desbordamiento aritmetico Int");
    local_42 = ssa_137;
    goto vega_block_37;
vega_block_39: ;
    ssa_139 = local_41.value.len;
    ssa_140 = INT64_C(1000);
    ssa_141 = ssa_139 != ssa_140;
    if (ssa_141) goto vega_block_41; else goto vega_block_42;
vega_block_40: ;
    lg_Map_Str_Str_clear(&local_41.value);
    lg_list_owned_str_clear(lg_owned_list_owned_str_mut(&local_33));
    lg_owned_Map_Str_Str_drop(&local_41);
    lg_owned_Map_Str_Str_drop(&local_40);
    lg_drop_List_Str(&local_33);
    lg_drop_List_Str(&local_32);
    lg_drop_Caja_Str(&local_30);
    lg_drop_Caja_Str(&local_29);
    lg_drop_Caja_Int(&local_24);
    lg_drop_Caja_Int(&local_23);
    lg_owned_Map_Int_Int_drop(&local_12);
    lg_owned_Map_Int_Int_drop(&local_11);
    lg_owned_list_i64_drop(&local_1);
    lg_owned_list_i64_drop(&local_0);
    return 0;
vega_block_41: ;
    local_49 = lg_owned_str_init(lg_lit("\105\122\122\117\122\072\040\155\141\160\141\040\144\145\040\164\145\170\164\157\163", 21), 0u, 37u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_49));
    lg_owned_str_drop(&local_49);
    goto vega_block_40;
vega_block_42: ;
    local_50 = lg_owned_str_init(lg_lit("\155\141\160\141\040\144\145\040\164\145\170\164\157\163\072\040\061\060\060\060", 20), 0u, 38u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_50));
    lg_owned_str_drop(&local_50);
    goto vega_block_40;
    (void)local_0;
    (void)local_1;
    (void)local_2;
    (void)local_3;
    (void)local_4;
    (void)local_5;
    (void)local_6;
    (void)local_7;
    (void)local_8;
    (void)local_9;
    (void)local_10;
    (void)local_11;
    (void)local_12;
    (void)local_13;
    (void)local_14;
    (void)local_15;
    (void)local_16;
    (void)local_17;
    (void)local_18;
    (void)local_19;
    (void)local_20;
    (void)local_21;
    (void)local_22;
    (void)local_23;
    (void)local_24;
    (void)local_25;
    (void)local_26;
    (void)local_27;
    (void)local_28;
    (void)local_29;
    (void)local_30;
    (void)local_31;
    (void)local_32;
    (void)local_33;
    (void)local_34;
    (void)local_35;
    (void)local_36;
    (void)local_37;
    (void)local_38;
    (void)local_39;
    (void)local_40;
    (void)local_41;
    (void)local_42;
    (void)local_43;
    (void)local_44;
    (void)local_45;
    (void)local_46;
    (void)local_47;
    (void)local_48;
    (void)local_49;
    (void)local_50;
    (void)ssa_0;
    (void)ssa_1;
    (void)ssa_2;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_5;
    (void)ssa_6;
    (void)ssa_7;
    (void)ssa_8;
    (void)ssa_9;
    (void)ssa_10;
    (void)ssa_11;
    (void)ssa_12;
    (void)ssa_13;
    (void)ssa_14;
    (void)ssa_16;
    (void)ssa_18;
    (void)ssa_19;
    (void)ssa_20;
    (void)ssa_21;
    (void)ssa_22;
    (void)ssa_24;
    (void)ssa_26;
    (void)ssa_27;
    (void)ssa_28;
    (void)ssa_29;
    (void)ssa_30;
    (void)ssa_32;
    (void)ssa_34;
    (void)ssa_35;
    (void)ssa_36;
    (void)ssa_37;
    (void)ssa_38;
    (void)ssa_39;
    (void)ssa_40;
    (void)ssa_41;
    (void)ssa_42;
    (void)ssa_43;
    (void)ssa_44;
    (void)ssa_45;
    (void)ssa_46;
    (void)ssa_47;
    (void)ssa_48;
    (void)ssa_49;
    (void)ssa_50;
    (void)ssa_51;
    (void)ssa_52;
    (void)ssa_54;
    (void)ssa_56;
    (void)ssa_57;
    (void)ssa_58;
    (void)ssa_59;
    (void)ssa_60;
    (void)ssa_62;
    (void)ssa_64;
    (void)ssa_65;
    (void)ssa_66;
    (void)ssa_67;
    (void)ssa_68;
    (void)ssa_70;
    (void)ssa_72;
    (void)ssa_73;
    (void)ssa_74;
    (void)ssa_75;
    (void)ssa_76;
    (void)ssa_77;
    (void)ssa_78;
    (void)ssa_80;
    (void)ssa_82;
    (void)ssa_83;
    (void)ssa_84;
    (void)ssa_85;
    (void)ssa_90;
    (void)ssa_91;
    (void)ssa_92;
    (void)ssa_94;
    (void)ssa_95;
    (void)ssa_96;
    (void)ssa_97;
    (void)ssa_98;
    (void)ssa_99;
    (void)ssa_100;
    (void)ssa_101;
    (void)ssa_102;
    (void)ssa_103;
    (void)ssa_105;
    (void)ssa_108;
    (void)ssa_109;
    (void)ssa_110;
    (void)ssa_111;
    (void)ssa_112;
    (void)ssa_113;
    (void)ssa_114;
    (void)ssa_115;
    (void)ssa_117;
    (void)ssa_119;
    (void)ssa_120;
    (void)ssa_121;
    (void)ssa_122;
    (void)ssa_123;
    (void)ssa_124;
    (void)ssa_125;
    (void)ssa_127;
    (void)ssa_131;
    (void)ssa_134;
    (void)ssa_135;
    (void)ssa_136;
    (void)ssa_137;
    (void)ssa_138;
    (void)ssa_139;
    (void)ssa_140;
    (void)ssa_141;
    (void)ssa_143;
    (void)ssa_145;
    (void)ssa_146;
    (void)ssa_147;
    (void)ssa_148;
    (void)ssa_149;
}

int64_t vega_identidad__Int(int64_t local_0) {
    int64_t ssa_0 = 0;
    goto vega_block_0;
vega_block_0: ;
    ssa_0 = local_0;
    return ssa_0;
    (void)local_0;
    (void)ssa_0;
}

lg_owned_str vega_identidad__Str(lg_owned_str local_0) {
    lg_owned_str ssa_0 = {0};
    goto vega_block_0;
vega_block_0: ;
    if (!local_0.active) lg_panic("Resource SSA MoveOwner en identidad__Str: slot local_0 inactivo");
    ssa_0 = lg_owned_str_move(&local_0);
    return lg_owned_str_move(&ssa_0);
    (void)local_0;
    (void)ssa_0;
}


/* Canonical verified Vega OwnerId manifest; generated from Resource SSA. */
struct vega_owner_identity { unsigned int function; unsigned int index; unsigned int kind; };
const struct vega_owner_identity vega_owner_identity_manifest[] = {
    {0u, 0u, 1u},
    {0u, 1u, 1u},
    {0u, 2u, 1u},
    {0u, 3u, 1u},
    {0u, 4u, 1u},
    {0u, 5u, 1u},
    {0u, 6u, 1u},
    {0u, 7u, 1u},
    {0u, 8u, 1u},
    {0u, 9u, 1u},
    {0u, 10u, 1u},
    {0u, 11u, 1u},
    {0u, 12u, 1u},
    {0u, 13u, 1u},
    {0u, 14u, 1u},
    {0u, 15u, 1u},
    {0u, 16u, 1u},
    {0u, 17u, 1u},
    {0u, 18u, 1u},
    {0u, 19u, 1u},
    {0u, 20u, 1u},
    {0u, 21u, 1u},
    {0u, 22u, 1u},
    {0u, 23u, 1u},
    {0u, 24u, 1u},
    {0u, 25u, 1u},
    {0u, 26u, 1u},
    {0u, 27u, 1u},
    {0u, 28u, 1u},
    {0u, 29u, 1u},
    {0u, 30u, 1u},
    {0u, 31u, 1u},
    {0u, 32u, 1u},
    {0u, 33u, 1u},
    {0u, 34u, 1u},
    {0u, 35u, 1u},
    {0u, 36u, 1u},
    {0u, 37u, 1u},
    {0u, 38u, 1u},
    {0u, 0u, 4u},
    {0u, 1u, 4u},
    {0u, 2u, 4u},
    {0u, 3u, 4u},
    {0u, 4u, 4u},
    {0u, 5u, 4u},
    {0u, 6u, 4u},
    {0u, 7u, 4u},
    {0u, 8u, 4u},
    {0u, 9u, 4u},
    {0u, 10u, 4u},
    {0u, 11u, 4u},
    {0u, 12u, 4u},
    {0u, 13u, 4u},
    {0u, 14u, 4u},
    {0u, 15u, 4u},
    {0u, 16u, 4u},
    {0u, 17u, 4u},
    {0u, 18u, 4u},
    {0u, 19u, 4u},
    {0u, 20u, 4u},
    {0u, 21u, 4u},
    {0u, 22u, 4u},
    {0u, 23u, 4u},
    {0u, 24u, 4u},
    {0u, 25u, 4u},
    {0u, 26u, 4u},
    {0u, 27u, 4u},
    {0u, 28u, 4u},
    {0u, 29u, 4u},
    {0u, 30u, 4u},
    {0u, 31u, 4u},
    {0u, 32u, 4u},
    {0u, 33u, 4u},
    {0u, 34u, 4u},
    {0u, 35u, 4u},
    {0u, 36u, 4u},
    {0u, 37u, 4u},
    {0u, 38u, 4u},
    {0u, 39u, 4u},
    {0u, 40u, 4u},
    {0u, 41u, 4u},
    {0u, 42u, 4u},
    {0u, 43u, 4u},
    {2u, 0u, 0u},
};
