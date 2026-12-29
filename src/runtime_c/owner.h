/* OwnerId físico para el backend Resource SSA. A diferencia de lg_str, este
 * contenedor lleva la identidad verificada a través de parámetros own y
 * retornos C por valor. El estado active impide consumir dos veces el token. */
typedef struct lg_owner_id {
    uint32_t function;
    uint32_t index;
    uint32_t kind;
} lg_owner_id;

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
