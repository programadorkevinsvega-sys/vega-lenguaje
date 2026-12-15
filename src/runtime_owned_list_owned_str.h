typedef struct lg_owned_list_owned_str {
    lg_list_owned_str value;
    lg_owner_id owner;
    uint8_t active;
} lg_owned_list_owned_str;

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
