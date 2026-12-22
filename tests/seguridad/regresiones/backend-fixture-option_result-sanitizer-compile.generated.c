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

/* C generado directamente desde Resource SSA verificada. */
typedef struct lg_Request lg_Request;
struct lg_Request {
    lg_owned_str f_method;
    lg_owned_str f_path;
    lg_owned_str f_body;
    lg_owned_str f_headers;
};
static inline lg_Request lg_move_Request(lg_Request *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Request moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Request(lg_Request *value);
static inline void lg_drop_Request(lg_Request *value);
static inline void lg_drop_Request(lg_Request *value) {
    if (value == NULL) return;
    lg_Request remaining = *value;
    memset(value, 0, sizeof(*value));
    (void)remaining;
    lg_owned_str_drop(&remaining.f_headers);
    lg_owned_str_drop(&remaining.f_body);
    lg_owned_str_drop(&remaining.f_path);
    lg_owned_str_drop(&remaining.f_method);
}
static inline lg_Error lg_move_Error(lg_Error *source) { if (source == NULL) lg_panic("move Error nulo"); lg_str_validate(source->msg); lg_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }
typedef struct { bool ok; union { int64_t ok_v; lg_Error err_v; } as; } lg_Result_Int_Error;
static inline lg_Result_Int_Error lg_move_Result_Int_Error(lg_Result_Int_Error *source) { if (source == NULL) lg_panic("move Result nulo"); lg_Result_Int_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Result_Int_Error(lg_Result_Int_Error *value) {
    if (value->ok) {
    } else {
        lg_drop_Error(&value->as.err_v);
    }
    value->ok = false;
}
lg_option_i64 vega_primero(lg_list_i64_view local_0);
lg_option_i64 vega_primero_propagado(lg_list_i64_view local_0);
lg_Result_Int_Error vega_convertir(lg_str local_0);
lg_Result_Int_Error vega_convertir_mas_uno(lg_str local_0);
int main(void);

lg_option_i64 vega_primero(lg_list_i64_view local_0) {
    lg_owned_list_i64 ssa_0 = {0};
    int64_t ssa_1 = 0;
    lg_option_i64 ssa_2 = {0};
    goto vega_block_0;
vega_block_0: ;
    ssa_1 = INT64_C(0);
    ssa_2 = lg_list_i64_get(local_0, ssa_1);
    return ssa_2;
    (void)local_0;
    (void)ssa_0;
    (void)ssa_1;
    (void)ssa_2;
}

lg_option_i64 vega_primero_propagado(lg_list_i64_view local_0) {
    int64_t local_1 = 0;
    lg_owned_list_i64 ssa_0 = {0};
    int64_t ssa_1 = 0;
    lg_option_i64 ssa_2 = {0};
    int64_t ssa_3 = 0;
    int64_t ssa_4 = 0;
    lg_option_i64 ssa_5 = {0};
    lg_option_i64 try_result_0 = {0};
    goto vega_block_0;
vega_block_0: ;
    ssa_1 = INT64_C(0);
    ssa_2 = lg_list_i64_get(local_0, ssa_1);
    if (!ssa_2.is_some) goto vega_block_2;
    ssa_3 = ssa_2.value;
    goto vega_block_1;
vega_block_1: ;
    local_1 = ssa_3;
    ssa_4 = local_1;
    ssa_5 = (lg_option_i64){ .is_some = true, .value = ssa_4 };
    return ssa_5;
vega_block_2: ;
    return (lg_option_i64){ .is_some = false, .value = 0 };
    (void)local_0;
    (void)local_1;
    (void)ssa_0;
    (void)ssa_1;
    (void)ssa_2;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_5;
}

lg_Result_Int_Error vega_convertir(lg_str local_0) {
    lg_Result_Int_Error local_1 = {0};
    lg_Result_Int_Error ssa_1 = {0};
    goto vega_block_0;
vega_block_0: ;
    { int64_t parsed_1 = 0; lg_Error parse_error_1 = {0}; if (lg_str_to_int(local_0, &parsed_1, &parse_error_1)) { local_1 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = parsed_1 } }; } else { local_1 = (lg_Result_Int_Error){ .ok = false, .as = { .err_v = parse_error_1 } }; } }
    return lg_move_Result_Int_Error(&local_1);
    (void)local_0;
    (void)local_1;
    (void)ssa_1;
}

lg_Result_Int_Error vega_convertir_mas_uno(lg_str local_0) {
    lg_Result_Int_Error local_1 = {0};
    int64_t local_2 = 0;
    lg_Result_Int_Error local_3 = {0};
    lg_Result_Int_Error ssa_1 = {0};
    int64_t ssa_2 = 0;
    int64_t ssa_3 = 0;
    int64_t ssa_4 = 0;
    int64_t ssa_5 = 0;
    lg_Result_Int_Error ssa_6 = {0};
    lg_Result_Int_Error try_result_0 = {0};
    goto vega_block_0;
vega_block_0: ;
    { int64_t parsed_1 = 0; lg_Error parse_error_1 = {0}; if (lg_str_to_int(local_0, &parsed_1, &parse_error_1)) { local_1 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = parsed_1 } }; } else { local_1 = (lg_Result_Int_Error){ .ok = false, .as = { .err_v = parse_error_1 } }; } }
    try_result_0 = lg_move_Result_Int_Error(&local_1);
    if (!try_result_0.ok) goto vega_block_2;
    ssa_2 = try_result_0.as.ok_v;
    lg_drop_Result_Int_Error(&try_result_0);
    goto vega_block_1;
vega_block_1: ;
    lg_drop_Result_Int_Error(&local_1);
    local_2 = ssa_2;
    ssa_3 = local_2;
    ssa_4 = INT64_C(1);
    if (__builtin_add_overflow(ssa_3, ssa_4, &ssa_5)) lg_panic("desbordamiento aritmetico Int");
    local_3 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = ssa_5 } };
    return lg_move_Result_Int_Error(&local_3);
vega_block_2: ;
    lg_drop_Result_Int_Error(&local_1);
    if (try_result_0.ok) lg_panic("propagación desde Result::Ok");
    lg_Error propagated_error_2 = lg_move_Error(&try_result_0.as.err_v);
    lg_drop_Result_Int_Error(&try_result_0);
    return (lg_Result_Int_Error){ .ok = false, .as = { .err_v = propagated_error_2 } };
    (void)local_0;
    (void)local_1;
    (void)local_2;
    (void)local_3;
    (void)ssa_1;
    (void)ssa_2;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_5;
    (void)ssa_6;
}

int main(void) {
    lg_option_i64 local_0 = {0};
    lg_Result_Int_Error local_1 = {0};
    lg_Result_Int_Error local_2 = {0};
    bool local_3 = false;
    lg_owned_str local_4 = {0};
    lg_owned_str local_5 = {0};
    lg_owned_str local_6 = {0};
    lg_option_i64 local_7 = {0};
    lg_owned_str local_8 = {0};
    lg_Result_Int_Error local_9 = {0};
    lg_Result_Int_Error local_10 = {0};
    lg_owned_str local_11 = {0};
    lg_owned_list_i64 local_12 = {0};
    lg_owned_list_i64 local_13 = {0};
    int64_t local_14 = 0;
    lg_owned_str local_15 = {0};
    lg_owned_str local_16 = {0};
    int64_t local_17 = 0;
    lg_owned_str local_18 = {0};
    lg_owned_str local_19 = {0};
    int64_t local_20 = 0;
    lg_owned_str local_21 = {0};
    lg_owned_str local_22 = {0};
    lg_owned_str local_23 = {0};
    lg_Result_Int_Error local_24 = {0};
    int64_t local_25 = 0;
    lg_owned_str local_26 = {0};
    lg_Error local_27 = {0};
    lg_owned_str local_28 = {0};
    lg_owned_str local_29 = {0};
    lg_Result_Int_Error local_30 = {0};
    int64_t local_31 = 0;
    lg_owned_str local_32 = {0};
    lg_Error local_33 = {0};
    lg_owned_str local_34 = {0};
    lg_owned_str local_35 = {0};
    lg_Result_Int_Error local_36 = {0};
    int64_t local_37 = 0;
    lg_owned_str local_38 = {0};
    lg_Error local_39 = {0};
    lg_owned_str local_40 = {0};
    lg_owned_str local_41 = {0};
    lg_Result_Int_Error local_42 = {0};
    int64_t local_43 = 0;
    lg_owned_str local_44 = {0};
    lg_Error local_45 = {0};
    lg_owned_str local_46 = {0};
    int64_t ssa_0 = 0;
    lg_option_i64 ssa_1 = {0};
    int64_t ssa_2 = 0;
    lg_Result_Int_Error ssa_3 = {0};
    lg_Result_Int_Error ssa_4 = {0};
    bool ssa_5 = false;
    lg_option_i64 ssa_6 = {0};
    int64_t ssa_7 = 0;
    lg_unit ssa_9 = (lg_unit)0; (void)ssa_9;
    lg_Result_Int_Error ssa_10 = {0};
    int64_t ssa_11 = 0;
    lg_unit ssa_13 = (lg_unit)0; (void)ssa_13;
    lg_option_i64 ssa_14 = {0};
    bool ssa_15 = false;
    bool ssa_16 = false;
    bool ssa_17 = false;
    lg_unit ssa_19 = (lg_unit)0; (void)ssa_19;
    lg_option_i64 ssa_20 = {0};
    lg_Result_Int_Error ssa_22 = {0};
    lg_option_i64 ssa_23 = {0};
    bool ssa_24 = false;
    lg_Result_Int_Error ssa_25 = {0};
    bool ssa_26 = false;
    bool ssa_27 = false;
    lg_unit ssa_29 = (lg_unit)0; (void)ssa_29;
    int64_t ssa_30 = 0;
    lg_owned_list_i64 ssa_31 = {0};
    lg_owned_list_i64 ssa_32 = {0};
    lg_option_i64 ssa_33 = {0};
    int64_t ssa_34 = 0;
    lg_unit ssa_36 = (lg_unit)0; (void)ssa_36;
    lg_unit ssa_38 = (lg_unit)0; (void)ssa_38;
    lg_owned_list_i64 ssa_39 = {0};
    lg_unit ssa_40 = (lg_unit)0; (void)ssa_40;
    lg_owned_list_i64 ssa_41 = {0};
    lg_option_i64 ssa_42 = {0};
    int64_t ssa_43 = 0;
    lg_unit ssa_45 = (lg_unit)0; (void)ssa_45;
    lg_unit ssa_47 = (lg_unit)0; (void)ssa_47;
    lg_owned_list_i64 ssa_48 = {0};
    lg_option_i64 ssa_49 = {0};
    int64_t ssa_50 = 0;
    lg_unit ssa_52 = (lg_unit)0; (void)ssa_52;
    lg_unit ssa_54 = (lg_unit)0; (void)ssa_54;
    lg_Result_Int_Error ssa_56 = {0};
    int64_t ssa_57 = 0;
    lg_unit ssa_59 = (lg_unit)0; (void)ssa_59;
    lg_unit ssa_61 = (lg_unit)0; (void)ssa_61;
    lg_Result_Int_Error ssa_63 = {0};
    int64_t ssa_64 = 0;
    lg_unit ssa_66 = (lg_unit)0; (void)ssa_66;
    lg_unit ssa_68 = (lg_unit)0; (void)ssa_68;
    lg_Result_Int_Error ssa_70 = {0};
    int64_t ssa_71 = 0;
    lg_unit ssa_73 = (lg_unit)0; (void)ssa_73;
    lg_unit ssa_75 = (lg_unit)0; (void)ssa_75;
    lg_Result_Int_Error ssa_77 = {0};
    int64_t ssa_78 = 0;
    lg_unit ssa_80 = (lg_unit)0; (void)ssa_80;
    lg_unit ssa_82 = (lg_unit)0; (void)ssa_82;
    goto vega_block_0;
vega_block_0: ;
    ssa_0 = INT64_C(8);
    ssa_1 = (lg_option_i64){ .is_some = true, .value = ssa_0 };
    local_0 = ssa_1;
    ssa_2 = INT64_C(9);
    local_1 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = ssa_2 } };
    lg_Result_Int_Error transfer_0 = lg_move_Result_Int_Error(&local_1);
    local_2 = lg_move_Result_Int_Error(&transfer_0);
    ssa_5 = local_2.ok;
    local_3 = ssa_5;
    ssa_6 = local_0;
    if (!ssa_6.is_some) lg_panic("unwrap de Option vacía");
    ssa_7 = ssa_6.value;
    local_4 = lg_owned_str_init(lg_int_to_str(ssa_7), 4u, 1u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_4));
    lg_owned_str_drop(&local_4);
    ssa_10 = lg_move_Result_Int_Error(&local_2);
    lg_Result_Int_Error result_unwrap_11 = lg_move_Result_Int_Error(&ssa_10);
    if (!result_unwrap_11.ok) lg_panic("unwrap sobre Err");
    ssa_11 = result_unwrap_11.as.ok_v;
    lg_drop_Result_Int_Error(&result_unwrap_11);
    local_5 = lg_owned_str_init(lg_int_to_str(ssa_11), 4u, 2u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_5));
    lg_owned_str_drop(&local_5);
    ssa_14 = local_0;
    ssa_15 = ssa_14.is_some;
    ssa_16 = local_3;
    ssa_17 = ssa_15 && ssa_16;
    if (ssa_17) goto vega_block_2; else goto vega_block_3;
vega_block_1: ;
    ssa_20 = (lg_option_i64 ){0};
    local_7 = ssa_20;
    local_8 = lg_owned_str_init(lg_lit("\170", 1), 4u, 4u, 1u);
    { int64_t parsed_22 = 0; lg_Error parse_error_22 = {0}; if (lg_str_to_int(lg_owned_str_borrow(&local_8), &parsed_22, &parse_error_22)) { local_9 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = parsed_22 } }; } else { local_9 = (lg_Result_Int_Error){ .ok = false, .as = { .err_v = parse_error_22 } }; } }
    lg_owned_str_drop(&local_8);
    lg_Result_Int_Error transfer_1 = lg_move_Result_Int_Error(&local_9);
    local_10 = lg_move_Result_Int_Error(&transfer_1);
    ssa_23 = local_7;
    ssa_24 = !ssa_23.is_some;
    ssa_26 = (!local_10.ok);
    ssa_27 = ssa_24 && ssa_26;
    if (ssa_27) goto vega_block_5; else goto vega_block_6;
vega_block_2: ;
    local_6 = lg_owned_str_init(lg_lit("\160\162\145\144\151\143\141\144\157\163\040\160\157\163\151\164\151\166\157\163", 20), 4u, 3u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_6));
    lg_owned_str_drop(&local_6);
    goto vega_block_1;
vega_block_3: ;
    goto vega_block_1;
vega_block_4: ;
    local_12 = lg_owned_list_i64_init(lg_list_i64_new(INT64_C(1)), 4u, 7u, 1u);
    ssa_30 = INT64_C(7);
    lg_list_i64_push(lg_owned_list_i64_mut(&local_12), ssa_30);
    lg_owned_list_i64 transfer_2 = lg_owned_list_i64_move(&local_12);
    local_13 = lg_owned_list_i64_move(&transfer_2);
    ssa_33 = vega_primero(lg_owned_list_i64_borrow(&local_13));
    if (ssa_33.is_some) { local_14 = ssa_33.value; goto vega_block_8; }
    if (!ssa_33.is_some) goto vega_block_9;
    goto vega_block_10;
vega_block_5: ;
    local_11 = lg_owned_str_init(lg_lit("\160\162\145\144\151\143\141\144\157\163\040\156\145\147\141\164\151\166\157\163", 20), 4u, 6u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_11));
    lg_owned_str_drop(&local_11);
    goto vega_block_4;
vega_block_6: ;
    goto vega_block_4;
vega_block_7: ;
    lg_list_i64_clear(lg_owned_list_i64_mut(&local_13));
    ssa_42 = vega_primero(lg_owned_list_i64_borrow(&local_13));
    if (ssa_42.is_some) { local_17 = ssa_42.value; goto vega_block_12; }
    if (!ssa_42.is_some) goto vega_block_13;
    goto vega_block_14;
vega_block_8: ;
    ssa_34 = local_14;
    local_15 = lg_owned_str_init(lg_int_to_str(ssa_34), 4u, 8u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_15));
    lg_owned_str_drop(&local_15);
    goto vega_block_7;
vega_block_9: ;
    local_16 = lg_owned_str_init(lg_lit("\157\160\164\151\157\156\040\141\165\163\145\156\164\145", 14), 4u, 9u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_16));
    lg_owned_str_drop(&local_16);
    goto vega_block_7;
vega_block_10: ;
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    __builtin_unreachable();
vega_block_11: ;
    ssa_49 = vega_primero_propagado(lg_owned_list_i64_borrow(&local_13));
    if (ssa_49.is_some) { local_20 = ssa_49.value; goto vega_block_16; }
    if (!ssa_49.is_some) goto vega_block_17;
    goto vega_block_18;
vega_block_12: ;
    ssa_43 = local_17;
    local_18 = lg_owned_str_init(lg_int_to_str(ssa_43), 4u, 10u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_18));
    lg_owned_str_drop(&local_18);
    goto vega_block_11;
vega_block_13: ;
    local_19 = lg_owned_str_init(lg_lit("\157\160\164\151\157\156\040\141\165\163\145\156\164\145", 14), 4u, 11u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_19));
    lg_owned_str_drop(&local_19);
    goto vega_block_11;
vega_block_14: ;
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    __builtin_unreachable();
vega_block_15: ;
    local_23 = lg_owned_str_init(lg_lit("\064\062", 2), 4u, 14u, 1u);
    local_24 = vega_convertir(lg_owned_str_borrow(&local_23));
    lg_owned_str_drop(&local_23);
    if (local_24.ok) goto vega_block_20;
    if ((!local_24.ok)) goto vega_block_21;
    goto vega_block_22;
vega_block_16: ;
    ssa_50 = local_20;
    local_21 = lg_owned_str_init(lg_int_to_str(ssa_50), 4u, 12u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_21));
    lg_owned_str_drop(&local_21);
    goto vega_block_15;
vega_block_17: ;
    local_22 = lg_owned_str_init(lg_lit("\157\160\164\151\157\156\040\160\162\157\160\141\147\141\144\157", 16), 4u, 13u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_22));
    lg_owned_str_drop(&local_22);
    goto vega_block_15;
vega_block_18: ;
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    __builtin_unreachable();
vega_block_19: ;
    lg_drop_Result_Int_Error(&local_24);
    local_29 = lg_owned_str_init(lg_lit("\156\157\040\145\163\040\156\165\155\145\162\157", 12), 4u, 18u, 1u);
    local_30 = vega_convertir(lg_owned_str_borrow(&local_29));
    lg_owned_str_drop(&local_29);
    if (local_30.ok) goto vega_block_24;
    if ((!local_30.ok)) goto vega_block_25;
    goto vega_block_26;
vega_block_20: ;
    local_25 = local_24.as.ok_v;
    ssa_57 = local_25;
    local_26 = lg_owned_str_init(lg_int_to_str(ssa_57), 4u, 16u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_26));
    lg_owned_str_drop(&local_26);
    goto vega_block_19;
vega_block_21: ;
    local_27 = lg_move_Error(&local_24.as.err_v);
    local_28 = lg_owned_str_init(lg_lit("\145\162\162\157\162\040\144\145\040\143\157\156\166\145\162\163\151\157\156", 19), 4u, 17u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_28));
    lg_owned_str_drop(&local_28);
    lg_drop_Error(&local_27);
    goto vega_block_19;
vega_block_22: ;
    lg_drop_Result_Int_Error(&local_24);
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    __builtin_unreachable();
vega_block_23: ;
    lg_drop_Result_Int_Error(&local_30);
    local_35 = lg_owned_str_init(lg_lit("\064\061", 2), 4u, 22u, 1u);
    local_36 = vega_convertir_mas_uno(lg_owned_str_borrow(&local_35));
    lg_owned_str_drop(&local_35);
    if (local_36.ok) goto vega_block_28;
    if ((!local_36.ok)) goto vega_block_29;
    goto vega_block_30;
vega_block_24: ;
    local_31 = local_30.as.ok_v;
    ssa_64 = local_31;
    local_32 = lg_owned_str_init(lg_int_to_str(ssa_64), 4u, 20u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_32));
    lg_owned_str_drop(&local_32);
    goto vega_block_23;
vega_block_25: ;
    local_33 = lg_move_Error(&local_30.as.err_v);
    local_34 = lg_owned_str_init(lg_lit("\145\162\162\157\162\040\144\145\040\143\157\156\166\145\162\163\151\157\156", 19), 4u, 21u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_34));
    lg_owned_str_drop(&local_34);
    lg_drop_Error(&local_33);
    goto vega_block_23;
vega_block_26: ;
    lg_drop_Result_Int_Error(&local_30);
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    __builtin_unreachable();
vega_block_27: ;
    lg_drop_Result_Int_Error(&local_36);
    local_41 = lg_owned_str_init(lg_lit("\156\157\040\145\163\040\156\165\155\145\162\157", 12), 4u, 26u, 1u);
    local_42 = vega_convertir_mas_uno(lg_owned_str_borrow(&local_41));
    lg_owned_str_drop(&local_41);
    if (local_42.ok) goto vega_block_32;
    if ((!local_42.ok)) goto vega_block_33;
    goto vega_block_34;
vega_block_28: ;
    local_37 = local_36.as.ok_v;
    ssa_71 = local_37;
    local_38 = lg_owned_str_init(lg_int_to_str(ssa_71), 4u, 24u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_38));
    lg_owned_str_drop(&local_38);
    goto vega_block_27;
vega_block_29: ;
    local_39 = lg_move_Error(&local_36.as.err_v);
    local_40 = lg_owned_str_init(lg_lit("\145\162\162\157\162\040\160\162\157\160\141\147\141\144\157", 15), 4u, 25u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_40));
    lg_owned_str_drop(&local_40);
    lg_drop_Error(&local_39);
    goto vega_block_27;
vega_block_30: ;
    lg_drop_Result_Int_Error(&local_36);
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    __builtin_unreachable();
vega_block_31: ;
    lg_drop_Result_Int_Error(&local_42);
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    return 0;
vega_block_32: ;
    local_43 = local_42.as.ok_v;
    ssa_78 = local_43;
    local_44 = lg_owned_str_init(lg_int_to_str(ssa_78), 4u, 28u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_44));
    lg_owned_str_drop(&local_44);
    goto vega_block_31;
vega_block_33: ;
    local_45 = lg_move_Error(&local_42.as.err_v);
    local_46 = lg_owned_str_init(lg_lit("\145\162\162\157\162\040\160\162\157\160\141\147\141\144\157", 15), 4u, 29u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_46));
    lg_owned_str_drop(&local_46);
    lg_drop_Error(&local_45);
    goto vega_block_31;
vega_block_34: ;
    lg_drop_Result_Int_Error(&local_42);
    lg_owned_list_i64_drop(&local_13);
    lg_owned_list_i64_drop(&local_12);
    lg_drop_Result_Int_Error(&local_10);
    lg_drop_Result_Int_Error(&local_9);
    lg_drop_Result_Int_Error(&local_2);
    lg_drop_Result_Int_Error(&local_1);
    __builtin_unreachable();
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
    (void)ssa_0;
    (void)ssa_1;
    (void)ssa_2;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_5;
    (void)ssa_6;
    (void)ssa_7;
    (void)ssa_9;
    (void)ssa_10;
    (void)ssa_11;
    (void)ssa_13;
    (void)ssa_14;
    (void)ssa_15;
    (void)ssa_16;
    (void)ssa_17;
    (void)ssa_19;
    (void)ssa_20;
    (void)ssa_22;
    (void)ssa_23;
    (void)ssa_24;
    (void)ssa_25;
    (void)ssa_26;
    (void)ssa_27;
    (void)ssa_29;
    (void)ssa_30;
    (void)ssa_31;
    (void)ssa_32;
    (void)ssa_33;
    (void)ssa_34;
    (void)ssa_36;
    (void)ssa_38;
    (void)ssa_39;
    (void)ssa_40;
    (void)ssa_41;
    (void)ssa_42;
    (void)ssa_43;
    (void)ssa_45;
    (void)ssa_47;
    (void)ssa_48;
    (void)ssa_49;
    (void)ssa_50;
    (void)ssa_52;
    (void)ssa_54;
    (void)ssa_56;
    (void)ssa_57;
    (void)ssa_59;
    (void)ssa_61;
    (void)ssa_63;
    (void)ssa_64;
    (void)ssa_66;
    (void)ssa_68;
    (void)ssa_70;
    (void)ssa_71;
    (void)ssa_73;
    (void)ssa_75;
    (void)ssa_77;
    (void)ssa_78;
    (void)ssa_80;
    (void)ssa_82;
}


/* Canonical verified Vega OwnerId manifest; generated from Resource SSA. */
struct vega_owner_identity { unsigned int function; unsigned int index; unsigned int kind; };
const struct vega_owner_identity vega_owner_identity_manifest[] = {
    {2u, 0u, 1u},
    {2u, 0u, 4u},
    {3u, 0u, 1u},
    {3u, 1u, 1u},
    {3u, 0u, 4u},
    {3u, 1u, 4u},
    {4u, 0u, 1u},
    {4u, 1u, 1u},
    {4u, 2u, 1u},
    {4u, 3u, 1u},
    {4u, 4u, 1u},
    {4u, 5u, 1u},
    {4u, 6u, 1u},
    {4u, 7u, 1u},
    {4u, 8u, 1u},
    {4u, 9u, 1u},
    {4u, 10u, 1u},
    {4u, 11u, 1u},
    {4u, 12u, 1u},
    {4u, 13u, 1u},
    {4u, 14u, 1u},
    {4u, 15u, 1u},
    {4u, 16u, 1u},
    {4u, 17u, 1u},
    {4u, 18u, 1u},
    {4u, 19u, 1u},
    {4u, 20u, 1u},
    {4u, 21u, 1u},
    {4u, 22u, 1u},
    {4u, 23u, 1u},
    {4u, 24u, 1u},
    {4u, 25u, 1u},
    {4u, 26u, 1u},
    {4u, 27u, 1u},
    {4u, 28u, 1u},
    {4u, 29u, 1u},
    {4u, 0u, 4u},
    {4u, 1u, 4u},
    {4u, 2u, 4u},
    {4u, 3u, 4u},
    {4u, 4u, 4u},
    {4u, 5u, 4u},
    {4u, 6u, 4u},
    {4u, 7u, 4u},
    {4u, 8u, 4u},
    {4u, 9u, 4u},
    {4u, 10u, 4u},
    {4u, 11u, 4u},
    {4u, 12u, 4u},
    {4u, 13u, 4u},
    {4u, 14u, 4u},
    {4u, 15u, 4u},
    {4u, 16u, 4u},
    {4u, 17u, 4u},
    {4u, 18u, 4u},
    {4u, 19u, 4u},
    {4u, 20u, 4u},
    {4u, 21u, 4u},
    {4u, 22u, 4u},
    {4u, 23u, 4u},
    {4u, 24u, 4u},
    {4u, 25u, 4u},
    {4u, 26u, 4u},
    {4u, 27u, 4u},
    {4u, 28u, 4u},
    {4u, 29u, 4u},
    {4u, 30u, 4u},
    {4u, 31u, 4u},
    {4u, 32u, 4u},
    {4u, 33u, 4u},
    {4u, 34u, 4u},
    {4u, 35u, 4u},
    {4u, 36u, 4u},
};
