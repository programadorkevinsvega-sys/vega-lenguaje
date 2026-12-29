#define LG_OWNER_ID_DYNAMIC_KIND UINT32_MAX
static uint64_t lg_dynamic_owner_counter = 1;

static inline lg_owner_id lg_dynamic_owner_id_next(void) {
    uint64_t id = __atomic_fetch_add(&lg_dynamic_owner_counter, 1, __ATOMIC_RELAXED);
    if (id == 0 || id == UINT64_MAX) {
        lg_panic("se agotaron los OwnerId dinamicos");
    }
    return (lg_owner_id){
        .function = (uint32_t)(id >> 32),
        .index = (uint32_t)id,
        .kind = LG_OWNER_ID_DYNAMIC_KIND
    };
}

typedef struct lg_owned_str {
    lg_str value;
    lg_owner_id owner;
    uint8_t active;
} lg_owned_str;

static inline bool lg_owner_id_equal(lg_owner_id left, lg_owner_id right) {
    return left.function == right.function
        && left.index == right.index
        && left.kind == right.kind;
}

static inline lg_owned_str lg_owned_str_init(
    lg_str value, uint32_t function, uint32_t index, uint32_t kind
) {
    lg_str_validate(value);
    lg_owned_str result = {
        .value = value,
        .owner = { function, index, kind },
        .active = 1
    };
    return result;
}

static inline void lg_owned_str_validate(const lg_owned_str *value) {
    if (value == NULL || value->active > 1) {
        lg_panic("estado lg_owned_str invalido");
    }
    if (value->active) {
        lg_str_validate(value->value);
    } else if (value->value.ptr != NULL || value->value.len != 0 || value->value.heap != 0
        || value->owner.function != 0 || value->owner.index != 0 || value->owner.kind != 0) {
        lg_panic("lg_owned_str inactivo conserva buffer o OwnerId");
    }
}

/* La transferencia conserva los tres componentes de OwnerId sin regenerarlos. */
static inline lg_owned_str lg_owned_str_move(lg_owned_str *source) {
    lg_owned_str_validate(source);
    if (!source->active) {
        lg_panic("transferencia de lg_owned_str inactivo");
    }
    lg_owned_str result = *source;
    source->value = (lg_str){ NULL, 0, 0 };
    source->owner = (lg_owner_id){ 0, 0, 0 };
    source->active = 0;
    return result;
}

/* read produce una vista lg_str sin copiar ni transferir el propietario. */
static inline lg_str lg_owned_str_borrow(const lg_owned_str *source) {
    lg_owned_str_validate(source);
    if (!source->active) {
        lg_panic("prestamo de lg_owned_str inactivo");
    }
    return source->value;
}

static inline void lg_owned_str_drop(lg_owned_str *value) {
    lg_owned_str_validate(value);
    if (value->active) {
        lg_drop_str(&value->value);
        value->owner = (lg_owner_id){ 0, 0, 0 };
        value->active = 0;
    }
}

static inline lg_owned_str lg_owned_str_clone_dynamic(const lg_owned_str *source) {
    lg_owned_str_validate(source);
    if (!source->active) {
        lg_panic("clonacion de lg_owned_str inactivo");
    }
    lg_owner_id owner = lg_dynamic_owner_id_next();
    return lg_owned_str_init(
        lg_clone_str(source->value),
        owner.function,
        owner.index,
        owner.kind
    );
}

typedef struct lg_list_i64 {
    int64_t *ptr;
    uint64_t *ids;
    int64_t len;
    int64_t cap;
} lg_list_i64;

typedef struct lg_list_i64_view {
    const int64_t *ptr;
    int64_t len;
} lg_list_i64_view;

typedef struct lg_option_i64 {
    bool is_some;
    int64_t value;
} lg_option_i64;

/* Validación estructural O(1): los IDs de cada slot se verifican al
 * retirarlos mediante lg_runtime_retire_id. No se recorre la lista en cada
 * push/reserve, lo que convertiría el crecimiento amortizado en O(n²). */
static inline void lg_list_i64_validate(const lg_list_i64 *list) {
    if (list == NULL || list->len < 0 || list->cap < 0 || list->len > list->cap) {
        lg_panic("estado lg_list_i64 invalido");
    }
    if (list->cap == 0) {
        if (list->len != 0 || list->ptr != NULL || list->ids != NULL) {
            lg_panic("buffer lg_list_i64 invalido");
        }
        return;
    }
    if (list->ptr == NULL || list->ids == NULL) {
        lg_panic("buffer lg_list_i64 ausente");
    }
}

static inline bool lg_list_i64_reserve(lg_list_i64 *list, int64_t requested) {
    lg_list_i64_validate(list);
    if (requested < 0) {
        lg_panic("capacidad lg_list_i64 fuera de rango");
    }
    if (requested <= list->cap) {
        return true;
    }
    int64_t capacity = list->cap > 0 ? list->cap : 4;
    while (capacity < requested) {
        if (capacity > INT64_MAX / 2) {
            capacity = requested;
            break;
        }
        capacity *= 2;
    }
    if ((uint64_t)capacity > SIZE_MAX / sizeof(int64_t)
        || (uint64_t)capacity > SIZE_MAX / sizeof(uint64_t)) {
        lg_panic("tamaño de lg_list_i64 fuera de rango");
    }
    size_t value_bytes = (size_t)capacity * sizeof(int64_t);
    size_t id_bytes = (size_t)capacity * sizeof(uint64_t);
    int64_t *values = lg_try_alloc(value_bytes);
    if (values == NULL) {
        return false;
    }
    uint64_t *ids = lg_try_alloc(id_bytes);
    if (ids == NULL) {
        lg_runtime_free(values);
        return false;
    }
    if (list->len > 0) {
        memcpy(values, list->ptr, (size_t)list->len * sizeof(int64_t));
        memcpy(ids, list->ids, (size_t)list->len * sizeof(uint64_t));
    }
    lg_runtime_release_list_storage(list->ptr, list->ids);
    list->ptr = values;
    list->ids = ids;
    list->cap = capacity;
    return true;
}

static inline lg_list_i64 lg_list_i64_new(int64_t capacity) {
    if (capacity < 0) {
        lg_panic("capacidad lg_list_i64 negativa");
    }
    lg_list_i64 list = { 0 };
    if (!lg_list_i64_reserve(&list, capacity)) {
        lg_panic("sin memoria para lg_list_i64");
    }
    return list;
}

static inline void lg_list_i64_push(lg_list_i64 *list, int64_t value) {
    lg_list_i64_validate(list);
    if (list->len == INT64_MAX || !lg_list_i64_reserve(list, list->len + 1)) {
        lg_panic("sin memoria para agregar a lg_list_i64");
    }
    list->ptr[list->len] = value;
    list->ids[list->len] = lg_dynamic_id_next();
    list->len++;
}

static inline void lg_list_i64_set(lg_list_i64 *list, int64_t index, int64_t value) {
    lg_list_i64_validate(list);
    if (index < 0 || index >= list->len) {
        lg_panic("indice fuera de rango");
    }
    uint64_t next_id = lg_dynamic_id_next();
    lg_runtime_retire_id(&list->ids[index]);
    list->ptr[index] = value;
    list->ids[index] = next_id;
}

static inline lg_list_i64_view lg_list_i64_borrow(const lg_list_i64 *list) {
    lg_list_i64_validate(list);
    return (lg_list_i64_view){ .ptr = list->ptr, .len = list->len };
}

static inline void lg_list_i64_view_validate(lg_list_i64_view view) {
    if (view.len < 0 || (view.len > 0 && view.ptr == NULL)) {
        lg_panic("vista lg_list_i64 invalida");
    }
}

static inline int64_t lg_list_i64_at(lg_list_i64_view view, int64_t index) {
    lg_list_i64_view_validate(view);
    if (index < 0 || index >= view.len) {
        lg_panic("indice fuera de rango");
    }
    return view.ptr[index];
}

static inline lg_option_i64 lg_list_i64_get(lg_list_i64_view view, int64_t index) {
    lg_list_i64_view_validate(view);
    if (index < 0 || index >= view.len) {
        return (lg_option_i64){ .is_some = false, .value = 0 };
    }
    return (lg_option_i64){ .is_some = true, .value = view.ptr[index] };
}

static inline bool lg_list_i64_contains(lg_list_i64_view view, int64_t value) {
    lg_list_i64_view_validate(view);
    for (int64_t i = 0; i < view.len; i++) {
        if (view.ptr[i] == value) {
            return true;
        }
    }
    return false;
}

static inline lg_option_i64 lg_list_i64_pop(lg_list_i64 *list) {
    lg_list_i64_validate(list);
    if (list->len == 0) {
        return (lg_option_i64){ .is_some = false, .value = 0 };
    }
    list->len--;
    int64_t value = list->ptr[list->len];
    list->ptr[list->len] = 0;
    lg_runtime_retire_id(&list->ids[list->len]);
    return (lg_option_i64){ .is_some = true, .value = value };
}

static inline void lg_list_i64_clear(lg_list_i64 *list) {
    lg_list_i64_validate(list);
    for (int64_t i = list->len; i-- > 0;) {
        list->ptr[i] = 0;
        lg_runtime_retire_id(&list->ids[i]);
    }
    list->len = 0;
}

