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

typedef struct lg_owned_list_i64 {
    lg_list_i64 value;
    lg_owner_id owner;
    uint8_t active;
} lg_owned_list_i64;

static inline lg_owned_list_i64 lg_owned_list_i64_init(
    lg_list_i64 value, uint32_t function, uint32_t index, uint32_t kind
) {
    lg_list_i64_validate(&value);
    return (lg_owned_list_i64){
        .value = value,
        .owner = { function, index, kind },
        .active = 1
    };
}

static inline void lg_owned_list_i64_validate(const lg_owned_list_i64 *value) {
    if (value == NULL || value->active > 1) {
        lg_panic("estado lg_owned_list_i64 invalido");
    }
    if (value->active) {
        lg_list_i64_validate(&value->value);
    } else if (value->value.ptr != NULL || value->value.ids != NULL
        || value->value.len != 0 || value->value.cap != 0
        || value->owner.function != 0 || value->owner.index != 0 || value->owner.kind != 0) {
        lg_panic("lg_owned_list_i64 inactivo conserva almacenamiento o OwnerId");
    }
}

static inline lg_owned_list_i64 lg_owned_list_i64_move(lg_owned_list_i64 *source) {
    lg_owned_list_i64_validate(source);
    if (!source->active) {
        lg_panic("transferencia de lg_owned_list_i64 inactivo");
    }
    lg_owned_list_i64 result = *source;
    source->value = (lg_list_i64){ 0 };
    source->owner = (lg_owner_id){ 0, 0, 0 };
    source->active = 0;
    return result;
}

static inline lg_list_i64_view lg_owned_list_i64_borrow(const lg_owned_list_i64 *source) {
    lg_owned_list_i64_validate(source);
    if (!source->active) {
        lg_panic("prestamo de lg_owned_list_i64 inactivo");
    }
    return lg_list_i64_borrow(&source->value);
}

static inline lg_list_i64 *lg_owned_list_i64_mut(lg_owned_list_i64 *source) {
    lg_owned_list_i64_validate(source);
    if (!source->active) {
        lg_panic("mutacion de lg_owned_list_i64 inactivo");
    }
    return &source->value;
}

static inline void lg_owned_list_i64_drop(lg_owned_list_i64 *value) {
    lg_owned_list_i64_validate(value);
    if (value->active) {
        lg_list_i64_drop(&value->value);
        value->owner = (lg_owner_id){ 0, 0, 0 };
        value->active = 0;
    }
}

typedef struct lg_list_owned_str {
    lg_owned_str *ptr;
    uint64_t *ids;
    int64_t len;
    int64_t cap;
} lg_list_owned_str;

typedef struct lg_list_owned_str_view {
    const lg_owned_str *ptr;
    int64_t len;
} lg_list_owned_str_view;

static inline void lg_list_owned_str_validate(const lg_list_owned_str *list) {
    if (list == NULL || list->len < 0 || list->cap < 0 || list->len > list->cap) {
        lg_panic("estado lg_list_owned_str invalido");
    }
    if (list->cap == 0) {
        if (list->len != 0 || list->ptr != NULL || list->ids != NULL) {
            lg_panic("buffer lg_list_owned_str invalido");
        }
        return;
    }
    if (list->ptr == NULL || list->ids == NULL) {
        lg_panic("buffer lg_list_owned_str ausente");
    }
    for (int64_t i = 0; i < list->len; i++) {
        if (list->ids[i] == 0) {
            lg_panic("ID de elemento lg_list_owned_str ausente");
        }
        lg_owned_str_validate(&list->ptr[i]);
        if (!list->ptr[i].active) {
            lg_panic("String inactivo dentro de lg_list_owned_str");
        }
    }
}

static inline bool lg_list_owned_str_reserve(lg_list_owned_str *list, int64_t requested) {
    lg_list_owned_str_validate(list);
    if (requested < 0) {
        lg_panic("capacidad lg_list_owned_str fuera de rango");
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
    if ((uint64_t)capacity > SIZE_MAX / sizeof(lg_owned_str)
        || (uint64_t)capacity > SIZE_MAX / sizeof(uint64_t)) {
        lg_panic("tamaño de lg_list_owned_str fuera de rango");
    }
    lg_owned_str *values = lg_try_alloc((size_t)capacity * sizeof(lg_owned_str));
    if (values == NULL) {
        return false;
    }
    uint64_t *ids = lg_try_alloc((size_t)capacity * sizeof(uint64_t));
    if (ids == NULL) {
        lg_runtime_free(values);
        return false;
    }
    if (list->len > 0) {
        memcpy(values, list->ptr, (size_t)list->len * sizeof(lg_owned_str));
        memcpy(ids, list->ids, (size_t)list->len * sizeof(uint64_t));
    }
    lg_runtime_release_list_storage(list->ptr, list->ids);
    list->ptr = values;
    list->ids = ids;
    list->cap = capacity;
    return true;
}

static inline lg_list_owned_str lg_list_owned_str_new(int64_t capacity) {
    if (capacity < 0) {
        lg_panic("capacidad lg_list_owned_str negativa");
    }
    lg_list_owned_str list = { 0 };
    if (!lg_list_owned_str_reserve(&list, capacity)) {
        lg_panic("sin memoria para lg_list_owned_str");
    }
    return list;
}

static inline void lg_list_owned_str_push(lg_list_owned_str *list, lg_owned_str value) {
    lg_list_owned_str_validate(list);
    lg_owned_str_validate(&value);
    if (!value.active) {
        lg_panic("push de lg_owned_str inactivo");
    }
    if (list->len == INT64_MAX
        || !lg_list_owned_str_reserve(list, list->len + 1)) {
        lg_panic("sin memoria para agregar a lg_list_owned_str");
    }
    list->ptr[list->len] = value;
    list->ids[list->len] = lg_dynamic_id_next();
    list->len++;
}

static inline lg_list_owned_str_view lg_list_owned_str_borrow(
    const lg_list_owned_str *list
) {
    lg_list_owned_str_validate(list);
    return (lg_list_owned_str_view){ .ptr = list->ptr, .len = list->len };
}

static inline void lg_list_owned_str_view_validate(lg_list_owned_str_view view) {
    if (view.len < 0 || (view.len > 0 && view.ptr == NULL)) {
        lg_panic("vista lg_list_owned_str invalida");
    }
}

static inline bool lg_list_owned_str_contains(
    lg_list_owned_str_view view,
    lg_str value
) {
    lg_list_owned_str_view_validate(view);
    lg_str_validate(value);
    for (int64_t i = 0; i < view.len; i++) {
        if (lg_str_eq(lg_owned_str_borrow(&view.ptr[i]), value)) {
            return true;
        }
    }
    return false;
}

static inline bool lg_list_owned_str_pop(lg_list_owned_str *list, lg_owned_str *out) {
    lg_list_owned_str_validate(list);
    if (out == NULL) {
        lg_panic("destino pop de lg_list_owned_str nulo");
    }
    lg_owned_str_validate(out);
    if (out->active) {
        lg_panic("destino pop de lg_list_owned_str ya activo");
    }
    if (list->len == 0) {
        *out = (lg_owned_str){ 0 };
        return false;
    }
    int64_t index = list->len - 1;
    *out = list->ptr[index];
    list->ptr[index] = (lg_owned_str){ 0 };
    lg_runtime_retire_id(&list->ids[index]);
    list->len = index;
    return true;
}

static inline void lg_list_owned_str_clear(lg_list_owned_str *list) {
    lg_list_owned_str_validate(list);
    for (int64_t i = list->len; i-- > 0;) {
        lg_owned_str_drop(&list->ptr[i]);
        lg_runtime_retire_id(&list->ids[i]);
    }
    list->len = 0;
}

static inline lg_list_owned_str lg_list_owned_str_clone_dynamic(
    lg_list_owned_str_view source
) {
    lg_list_owned_str_view_validate(source);
    lg_list_owned_str result = lg_list_owned_str_new(source.len);
    for (int64_t i = 0; i < source.len; i++) {
        lg_list_owned_str_push(
            &result,
            lg_owned_str_clone_dynamic(&source.ptr[i])
        );
    }
    return result;
}

static inline void lg_list_owned_str_drop(lg_list_owned_str *list) {
    lg_list_owned_str_validate(list);
    lg_list_owned_str_clear(list);
    lg_runtime_release_list_storage(list->ptr, list->ids);
    *list = (lg_list_owned_str){ 0 };
}

typedef struct lg_owned_list_owned_str {
    lg_list_owned_str value;
    lg_owner_id owner;
    uint8_t active;
} lg_owned_list_owned_str;

