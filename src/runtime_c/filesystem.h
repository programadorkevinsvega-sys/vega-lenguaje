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

