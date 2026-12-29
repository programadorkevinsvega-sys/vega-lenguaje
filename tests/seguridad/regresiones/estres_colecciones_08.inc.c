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
if (source == NULL || source->active != 1 || !source->is_some) lg_panic("unwrap sobre None");
lg_owned_str result = lg_owned_str_move(&source->value);
source->is_some = false;
return result;
}
static inline void lg_drop_Caja_Int(lg_Caja_Int *value);
static inline void lg_drop_Caja_Str(lg_Caja_Str *value);
static inline void lg_drop_Request(lg_Request *value);
static inline void lg_drop_Caja_Int(lg_Caja_Int *value) {
}
static inline void lg_drop_Caja_Str(lg_Caja_Str *value) {
    lg_owned_str_drop(&value->f_valor);
}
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
int main(void);
int64_t vega_identidad__Int(int64_t local_0);
lg_owned_str vega_identidad__Str(lg_owned_str local_0);

