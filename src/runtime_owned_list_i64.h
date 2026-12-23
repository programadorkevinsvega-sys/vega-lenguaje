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
