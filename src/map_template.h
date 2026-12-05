/* Plantilla de Map[K, V] (tabla hash con orden de inserción).
 * El generador sustituye: @N@ (tipo C del mapa), @M@ (nombre mangled), @K@, @V@,
 * @OPT@ (Option[V]), @LK@ (List[K]) y @LV@ (List[V]).
 * Antes de este texto el generador define, para cada instancia:
 *   @N@_hash(K), @N@_eq(K, K), @N@_dropk(K*), @N@_clonek(K),
 *   @N@_dropv(V*), @N@_clonev(V)
 * (los de drop/clone quedan vacíos si el tipo no tiene memoria propia).
 *
 * Diseño: `ents` guarda las entradas en orden de inserción (las borradas
 * quedan marcadas con live=0) e `idx` es una tabla de direccionamiento abierto
 * (-1 vacía, -2 borrada, >=0 posición en `ents`). Siempre queda al menos la
 * mitad de `idx` libre, así que toda búsqueda termina. */
typedef struct { @K@ key; @V@ val; uint64_t hash; uint64_t key_id; uint64_t value_id; uint8_t live; } @N@_ent;
typedef struct { @N@_ent *ents; int64_t n; int64_t ecap; int64_t *idx; int64_t icap; int64_t len; } @N@;

static inline @N@ @N@_new(void) {
    @N@ m = { 0, 0, 0, 0, 0, 0 };
    return m;
}

static inline int64_t @N@_find(@N@ m, @K@ key, uint64_t h) {
    if (m.icap == 0) return -1;
    uint64_t mask = (uint64_t)m.icap - 1;
    for (uint64_t s = h & mask;; s = (s + 1) & mask) {
        int64_t e = m.idx[s];
        if (e == -1) return -1;
        if (e >= 0 && m.ents[e].hash == h && @N@_eq(m.ents[e].key, key)) return e;
    }
}

/* Compacta las entradas vivas y reconstruye el índice con capacidad new_ecap. */
static inline void @N@_rebuild(@N@ *m, int64_t new_ecap) {
    int64_t icap = 8;
    while (icap < new_ecap * 2) icap *= 2;
    @N@_ent *ne = (@N@_ent *)lg_alloc((size_t)new_ecap * sizeof(@N@_ent));
    int64_t *ni = (int64_t *)lg_alloc((size_t)icap * sizeof(int64_t));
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
    lg_free(m->ents);
    lg_free(m->idx);
    m->ents = ne;
    m->idx = ni;
    m->n = k;
    m->ecap = new_ecap;
    m->icap = icap;
}

/* Inserta o reemplaza. Se queda con la clave y el valor (los consume). */
static inline void @N@_set(@N@ *m, @K@ key, @V@ val) {
    uint64_t h = @N@_hash(key);
    int64_t e = @N@_find(*m, key, h);
    if (e >= 0) {
        uint64_t discarded_key_id = lg_dynamic_id_next();
        lg_dynamic_id_retire(&discarded_key_id);
        @N@_dropk(&key);
        lg_dynamic_id_retire(&m->ents[e].value_id);
        @N@_dropv(&m->ents[e].val);
        m->ents[e].val = val;
        m->ents[e].value_id = lg_dynamic_id_next();
        return;
    }
    if (m->n == m->ecap) {
        int64_t ne = (m->len + 1) * 2;
        if (ne < 4) ne = 4;
        @N@_rebuild(m, ne);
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

static inline bool @N@_contains_key(@N@ m, @K@ key) {
    return @N@_find(m, key, @N@_hash(key)) >= 0;
}

/* Puntero al valor; falla con un panic si la clave no existe. */
static inline @V@ *@N@_at(@N@ m, @K@ key) {
    int64_t e = @N@_find(m, key, @N@_hash(key));
    if (e < 0) lg_panic("clave no encontrada");
    return &m.ents[e].val;
}

/* Copia del valor (clon si tiene memoria propia). */
static inline @OPT@ @N@_get(@N@ m, @K@ key) {
    @OPT@ r;
    memset(&r, 0, sizeof r);
    int64_t e = @N@_find(m, key, @N@_hash(key));
    if (e >= 0) {
        r.is_some = true;
        r.value = @N@_clonev(m.ents[e].val);
    }
    return r;
}

/* Quita la clave y devuelve su valor (movido). */
static inline @OPT@ @N@_remove(@N@ *m, @K@ key) {
    @OPT@ r;
    memset(&r, 0, sizeof r);
    uint64_t h = @N@_hash(key);
    int64_t e = @N@_find(*m, key, h);
    if (e >= 0) {
        uint64_t mask = (uint64_t)m->icap - 1;
        uint64_t s = h & mask;
        while (m->idx[s] != e) s = (s + 1) & mask;
        m->idx[s] = -2;
        r.is_some = true;
        r.value = m->ents[e].val;
        lg_dynamic_id_retire(&m->ents[e].value_id);
        lg_dynamic_id_retire(&m->ents[e].key_id);
        @N@_dropk(&m->ents[e].key);
        m->ents[e].live = 0;
        m->len--;
    }
    return r;
}

static inline @LK@ @N@_keys(@N@ m) {
    @LK@ r = { 0, 0, 0, 0 };
    for (int64_t i = 0; i < m.n; i++) {
        if (m.ents[i].live) @LK@_push(&r, @N@_clonek(m.ents[i].key));
    }
    return r;
}

static inline @LV@ @N@_values(@N@ m) {
    @LV@ r = { 0, 0, 0, 0 };
    for (int64_t i = 0; i < m.n; i++) {
        if (m.ents[i].live) @LV@_push(&r, @N@_clonev(m.ents[i].val));
    }
    return r;
}

static inline void @N@_clear(@N@ *m) {
    for (int64_t i = m->n; i-- > 0;) {
        if (m->ents[i].live) {
            lg_dynamic_id_retire(&m->ents[i].value_id);
            @N@_dropv(&m->ents[i].val);
            lg_dynamic_id_retire(&m->ents[i].key_id);
            @N@_dropk(&m->ents[i].key);
            m->ents[i].live = 0;
        }
    }
    lg_free(m->ents);
    lg_free(m->idx);
    m->ents = 0;
    m->idx = 0;
    m->n = 0;
    m->ecap = 0;
    m->icap = 0;
    m->len = 0;
}

static inline void lg_drop_@M@(@N@ *v) { @N@_clear(v); }

static inline @N@ lg_clone_@M@(@N@ v) {
    @N@ r = @N@_new();
    for (int64_t i = 0; i < v.n; i++) {
        if (v.ents[i].live) @N@_set(&r, @N@_clonek(v.ents[i].key), @N@_clonev(v.ents[i].val));
    }
    return r;
}
