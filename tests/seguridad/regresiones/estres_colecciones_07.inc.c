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

