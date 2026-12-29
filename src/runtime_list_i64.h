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

static inline lg_list_i64 lg_list_i64_clone(lg_list_i64_view source) {
    lg_list_i64_view_validate(source);
    lg_list_i64 result = lg_list_i64_new(source.len);
    for (int64_t i = 0; i < source.len; i++) {
        lg_list_i64_push(&result, source.ptr[i]);
    }
    return result;
}

static inline void lg_list_i64_drop(lg_list_i64 *list) {
    lg_list_i64_validate(list);
    lg_list_i64_clear(list);
    lg_runtime_release_list_storage(list->ptr, list->ids);
    *list = (lg_list_i64){ 0 };
}
