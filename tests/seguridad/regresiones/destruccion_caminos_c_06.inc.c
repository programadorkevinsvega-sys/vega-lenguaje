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
typedef struct lg_Item lg_Item;
typedef struct lg_Envelope lg_Envelope;
typedef struct lg_Request lg_Request;
struct lg_Item {
    lg_owned_str f_name;
    lg_owned_str f_detail;
};
static inline lg_Item lg_move_Item(lg_Item *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Item moved = *source; memset(source, 0, sizeof(*source)); return moved; }
struct lg_Envelope {
    lg_Item f_item;
    lg_owned_list_owned_str f_tags;
};
static inline lg_Envelope lg_move_Envelope(lg_Envelope *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Envelope moved = *source; memset(source, 0, sizeof(*source)); return moved; }
struct lg_Request {
    lg_owned_str f_method;
    lg_owned_str f_path;
    lg_owned_str f_body;
    lg_owned_str f_headers;
};
static inline lg_Request lg_move_Request(lg_Request *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Request moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Envelope(lg_Envelope *value);
static inline void lg_drop_Item(lg_Item *value);
static inline void lg_drop_Request(lg_Request *value);
typedef struct { lg_Envelope *ptr; uint64_t *ids; int64_t len; int64_t cap; } lg_list_Envelope;
typedef struct { const lg_Envelope *ptr; int64_t len; } lg_list_Envelope_view;
/* Validacion estructural O(1); los slots se validan al consumirlos. */
static inline void lg_list_Envelope_validate(const lg_list_Envelope *list) {
if (list == NULL || list->len < 0 || list->cap < 0 || list->len > list->cap) lg_panic("estado lg_list_Envelope invalido");
if (list->cap == 0) { if (list->len != 0 || list->ptr != NULL || list->ids != NULL) lg_panic("buffer lg_list_Envelope invalido"); return; }
if (list->ptr == NULL || list->ids == NULL) lg_panic("buffer lg_list_Envelope ausente");
/* Los slots se comprueban al consumirlos, no en cada push/reserve. */
}
static inline void lg_list_Envelope_view_validate(lg_list_Envelope_view view) { if (view.len < 0 || (view.len > 0 && view.ptr == NULL)) lg_panic("vista lg_list_Envelope invalida"); }
static inline bool lg_list_Envelope_reserve(lg_list_Envelope *l, int64_t requested) {
lg_list_Envelope_validate(l);
if (requested < 0) lg_panic("capacidad lg_list_Envelope fuera de rango");
if (requested <= l->cap) return true;
int64_t capacity = l->cap > 0 ? l->cap : 4;
while (capacity < requested) { if (capacity > INT64_MAX / 2) { capacity = requested; break; } capacity *= 2; }
if ((uint64_t)capacity > SIZE_MAX / sizeof(lg_Envelope) || (uint64_t)capacity > SIZE_MAX / sizeof(uint64_t)) lg_panic("tamaño lg_list_Envelope fuera de rango");
lg_Envelope *values = lg_runtime_realloc(l->ptr, (size_t)capacity * sizeof(lg_Envelope));
l->ptr = values;
uint64_t *ids = lg_try_alloc((size_t)capacity * sizeof(uint64_t));
if (ids == NULL) return false;
if (l->len > 0) memcpy(ids, l->ids, (size_t)l->len * sizeof(uint64_t));
lg_runtime_free(l->ids);
l->ids = ids; l->cap = capacity; return true;
}
static inline void lg_list_Envelope_push(lg_list_Envelope *list, lg_Envelope value) {
lg_list_Envelope_validate(list);

if (list->len == INT64_MAX || !lg_list_Envelope_reserve(list, list->len + 1)) lg_panic("sin memoria para lg_list_Envelope");
list->ptr[list->len] = value; list->ids[list->len] = lg_dynamic_id_next(); list->len++;
}
static inline lg_Envelope lg_list_Envelope_clone_element(lg_Envelope value) { (void)value; lg_panic("clonación de tipo propietario no soportada"); return (lg_Envelope){ 0 }; }
static inline lg_list_Envelope lg_list_Envelope_clone(lg_list_Envelope_view source) {
lg_list_Envelope_view_validate(source); lg_list_Envelope result = { 0 };
for (int64_t i = 0; i < source.len; i++) lg_list_Envelope_push(&result, lg_list_Envelope_clone_element(source.ptr[i]));
return result;
}
static inline lg_list_Envelope lg_list_Envelope_new(int64_t capacity) {
if (capacity < 0) lg_panic("capacidad lg_list_Envelope negativa");
lg_list_Envelope result = { 0 };
if (!lg_list_Envelope_reserve(&result, capacity)) lg_panic("sin memoria para lg_list_Envelope");
return result;
}
static inline void lg_list_Envelope_clear(lg_list_Envelope *list) {
lg_list_Envelope_validate(list);
for (int64_t i = list->len; i-- > 0;) {  lg_runtime_retire_id(&list->ids[i]); lg_drop_Envelope(&list->ptr[i]); }
list->len = 0;
}
static inline void lg_list_Envelope_drop(lg_list_Envelope *list) {
lg_list_Envelope_validate(list);
for (int64_t i = list->len; i-- > 0;) {  lg_runtime_retire_id(&list->ids[i]); lg_drop_Envelope(&list->ptr[i]); }
lg_runtime_release_list_storage(list->ptr, list->ids); *list = (lg_list_Envelope){ 0 };
}
static inline void lg_drop_List_Envelope(lg_list_Envelope *v) {
    (void)v;
    for (int64_t i = v->len; i-- > 0;) {
        lg_runtime_retire_id(&v->ids[i]);
        lg_drop_Envelope(&v->ptr[i]);
    }
    lg_runtime_release_list_storage(v->ptr, v->ids);
    v->ptr = NULL; v->ids = NULL; v->len = 0; v->cap = 0;
}
typedef struct { lg_list_Envelope value; lg_owner_id owner; uint8_t active; } lg_owned_list_Envelope;
static inline void lg_owned_list_Envelope_validate(const lg_owned_list_Envelope *source) {
if (source == NULL || source->active > 1) lg_panic("estado lg_owned_list_Envelope invalido");
if (source->active) lg_list_Envelope_validate(&source->value);
else if (source->value.ptr != NULL || source->value.ids != NULL || source->value.len != 0 || source->value.cap != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic("lg_owned_list_Envelope inactivo conserva almacenamiento u OwnerId");
}
static inline lg_owned_list_Envelope lg_owned_list_Envelope_init(lg_list_Envelope value, uint32_t function, uint32_t index, uint32_t kind) { lg_list_Envelope_validate(&value); return (lg_owned_list_Envelope){ .value = value, .owner = { function, index, kind }, .active = 1 }; }
static inline lg_owned_list_Envelope lg_owned_list_Envelope_move(lg_owned_list_Envelope *source) { lg_owned_list_Envelope_validate(source); if (!source->active) lg_panic("transferencia de lg_owned_list_Envelope inactivo"); lg_owned_list_Envelope moved = *source; *source = (lg_owned_list_Envelope){ 0 }; return moved; }
static inline lg_list_Envelope_view lg_owned_list_Envelope_borrow(const lg_owned_list_Envelope *source) { lg_owned_list_Envelope_validate(source); if (!source->active) lg_panic("prestamo de lg_owned_list_Envelope inactivo"); return (lg_list_Envelope_view){ .ptr = source->value.ptr, .len = source->value.len }; }
static inline lg_list_Envelope *lg_owned_list_Envelope_mut(lg_owned_list_Envelope *source) { lg_owned_list_Envelope_validate(source); if (!source->active) lg_panic("mutacion de lg_owned_list_Envelope inactivo"); return &source->value; }
static inline void lg_owned_list_Envelope_drop(lg_owned_list_Envelope *source) { lg_owned_list_Envelope_validate(source); if (source->active) { lg_drop_List_Envelope(&source->value); source->owner = (lg_owner_id){ 0, 0, 0 }; source->active = 0; } }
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

