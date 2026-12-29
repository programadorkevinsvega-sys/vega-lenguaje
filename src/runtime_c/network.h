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

