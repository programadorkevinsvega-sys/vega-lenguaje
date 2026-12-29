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

/* C generado directamente desde Resource SSA verificada. */
typedef struct lg_Request lg_Request;
struct lg_Request {
    lg_owned_str f_method;
    lg_owned_str f_path;
    lg_owned_str f_body;
    lg_owned_str f_headers;
};
static inline lg_Request lg_move_Request(lg_Request *source) { if (source == NULL) lg_panic("move de struct nulo"); lg_Request moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Request(lg_Request *value);
static inline void lg_drop_Request(lg_Request *value);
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
static inline lg_Error lg_move_Error(lg_Error *source) { if (source == NULL) lg_panic("move Error nulo"); lg_str_validate(source->msg); lg_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }
typedef struct { bool ok; union { int64_t ok_v; lg_Error err_v; } as; } lg_Result_Int_Error;
static inline lg_Result_Int_Error lg_move_Result_Int_Error(lg_Result_Int_Error *source) { if (source == NULL) lg_panic("move Result nulo"); lg_Result_Int_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Result_Int_Error(lg_Result_Int_Error *value) {
    if (value->ok) {
    } else {
        lg_drop_Error(&value->as.err_v);
    }
    value->ok = false;
}
lg_option_i64 vega_primero(lg_list_i64_view local_0);
lg_option_i64 vega_primero_propagado(lg_list_i64_view local_0);
lg_Result_Int_Error vega_convertir(lg_str local_0);
lg_Result_Int_Error vega_convertir_mas_uno(lg_str local_0);
int main(void);

lg_option_i64 vega_primero(lg_list_i64_view local_0) {
    lg_owned_list_i64 ssa_0 = {0};
    int64_t ssa_1 = 0;
    lg_option_i64 ssa_2 = {0};
    goto vega_block_0;
vega_block_0: ;
    ssa_1 = INT64_C(0);
    ssa_2 = lg_list_i64_get(local_0, ssa_1);
    return ssa_2;
    (void)local_0;
    (void)ssa_0;
    (void)ssa_1;
    (void)ssa_2;
}

lg_option_i64 vega_primero_propagado(lg_list_i64_view local_0) {
    int64_t local_1 = 0;
    lg_owned_list_i64 ssa_0 = {0};
    int64_t ssa_1 = 0;
    lg_option_i64 ssa_2 = {0};
    int64_t ssa_3 = 0;
    int64_t ssa_4 = 0;
    lg_option_i64 ssa_5 = {0};
    lg_option_i64 try_result_0 = {0};
    goto vega_block_0;
vega_block_0: ;
    ssa_1 = INT64_C(0);
    ssa_2 = lg_list_i64_get(local_0, ssa_1);
    if (!ssa_2.is_some) goto vega_block_2;
    ssa_3 = ssa_2.value;
    goto vega_block_1;
vega_block_1: ;
    local_1 = ssa_3;
    ssa_4 = local_1;
    ssa_5 = (lg_option_i64){ .is_some = true, .value = ssa_4 };
    return ssa_5;
vega_block_2: ;
    return (lg_option_i64){ .is_some = false, .value = 0 };
    (void)local_0;
    (void)local_1;
    (void)ssa_0;
    (void)ssa_1;
    (void)ssa_2;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_5;
}

lg_Result_Int_Error vega_convertir(lg_str local_0) {
    lg_Result_Int_Error local_1 = {0};
    lg_Result_Int_Error ssa_1 = {0};
    goto vega_block_0;
vega_block_0: ;
    { int64_t parsed_1 = 0; lg_Error parse_error_1 = {0}; if (lg_str_to_int(local_0, &parsed_1, &parse_error_1)) { local_1 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = parsed_1 } }; } else { local_1 = (lg_Result_Int_Error){ .ok = false, .as = { .err_v = parse_error_1 } }; } }
    return lg_move_Result_Int_Error(&local_1);
    (void)local_0;
    (void)local_1;
    (void)ssa_1;
}

lg_Result_Int_Error vega_convertir_mas_uno(lg_str local_0) {
    lg_Result_Int_Error local_1 = {0};
    int64_t local_2 = 0;
    lg_Result_Int_Error local_3 = {0};
    lg_Result_Int_Error ssa_1 = {0};
    int64_t ssa_2 = 0;
    int64_t ssa_3 = 0;
    int64_t ssa_4 = 0;
    int64_t ssa_5 = 0;
    lg_Result_Int_Error ssa_6 = {0};
    lg_Result_Int_Error try_result_0 = {0};
    goto vega_block_0;
vega_block_0: ;
    { int64_t parsed_1 = 0; lg_Error parse_error_1 = {0}; if (lg_str_to_int(local_0, &parsed_1, &parse_error_1)) { local_1 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = parsed_1 } }; } else { local_1 = (lg_Result_Int_Error){ .ok = false, .as = { .err_v = parse_error_1 } }; } }
    try_result_0 = lg_move_Result_Int_Error(&local_1);
    if (!try_result_0.ok) goto vega_block_2;
    ssa_2 = try_result_0.as.ok_v;
    lg_drop_Result_Int_Error(&try_result_0);
    goto vega_block_1;
vega_block_1: ;
    lg_drop_Result_Int_Error(&local_1);
    local_2 = ssa_2;
    ssa_3 = local_2;
    ssa_4 = INT64_C(1);
    if (__builtin_add_overflow(ssa_3, ssa_4, &ssa_5)) lg_panic("desbordamiento aritmetico Int");
    local_3 = (lg_Result_Int_Error){ .ok = true, .as = { .ok_v = ssa_5 } };
    return lg_move_Result_Int_Error(&local_3);
vega_block_2: ;
    lg_drop_Result_Int_Error(&local_1);
    if (try_result_0.ok) lg_panic("propagación desde Result::Ok");
    lg_Error propagated_error_2 = lg_move_Error(&try_result_0.as.err_v);
    lg_drop_Result_Int_Error(&try_result_0);
    return (lg_Result_Int_Error){ .ok = false, .as = { .err_v = propagated_error_2 } };
    (void)local_0;
    (void)local_1;
    (void)local_2;
    (void)local_3;
    (void)ssa_1;
    (void)ssa_2;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_5;
    (void)ssa_6;
}

