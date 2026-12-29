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

