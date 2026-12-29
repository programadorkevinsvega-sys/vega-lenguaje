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

