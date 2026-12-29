/* Runtime del lenguaje (v0). Se incluye al inicio de todo programa generado.
 * Requiere GCC o Clang (usa expresiones de sentencia `({ ... })`).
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
#include <sys/types.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <netinet/in.h>
#include <arpa/inet.h>

typedef struct { const char *ptr; int64_t len; uint8_t heap; } lg_str;
typedef uint8_t lg_unit;
typedef struct { lg_str msg; } lg_Error;

static inline lg_str lg_lit(const char *p, int64_t n) {
    lg_str s = { p, n, 0 };
    return s;
}

__attribute__((noreturn)) static inline void lg_panic(const char *m) {
    fprintf(stderr, "panic: %s\n", m);
    exit(101);
}

static inline void *lg_alloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) lg_panic("sin memoria");
    return p;
}

static inline void *lg_realloc(void *p, size_t n) {
    void *q = realloc(p, n ? n : 1);
    if (!q) lg_panic("sin memoria");
    return q;
}

static inline void lg_drop_str(lg_str *s) {
    if (s->heap) {
        free((void *)s->ptr);
        s->heap = 0;
    }
}

/* Copia profunda: una vista estática se comparte; un buffer propio se duplica. */
static inline lg_str lg_clone_str(lg_str s) {
    if (!s.heap) return s;
    char *p = (char *)lg_alloc((size_t)s.len + 1);
    if (s.len) memcpy(p, s.ptr, (size_t)s.len);
    p[s.len] = 0;
    lg_str r = { p, s.len, 1 };
    return r;
}

static inline lg_str lg_str_concat(lg_str a, lg_str b) {
    char *p = (char *)lg_alloc((size_t)(a.len + b.len) + 1);
    if (a.len) memcpy(p, a.ptr, (size_t)a.len);
    if (b.len) memcpy(p + a.len, b.ptr, (size_t)b.len);
    p[a.len + b.len] = 0;
    lg_str s = { p, a.len + b.len, 1 };
    return s;
}

static inline bool lg_str_eq(lg_str a, lg_str b) {
    return a.len == b.len && (a.len == 0 || memcmp(a.ptr, b.ptr, (size_t)a.len) == 0);
}

static inline lg_unit lg_print_str(lg_str s) {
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

