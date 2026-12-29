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

