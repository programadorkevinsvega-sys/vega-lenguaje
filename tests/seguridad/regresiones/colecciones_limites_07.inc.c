/* Copia del valor (clon si tiene memoria propia). */
static inline lg_option_i64 lg_Map_Str_Int_get(lg_Map_Str_Int m, lg_str key) {
    lg_option_i64 r;
    memset(&r, 0, sizeof r);

    int64_t e = lg_Map_Str_Int_find(m, key, lg_hash_mix(m.seed, lg_Map_Str_Int_hash(key)));
    if (e >= 0) {
        r.is_some = true;
        r.value = lg_Map_Str_Int_clonev(m.ents[e].val);
    }
    return r;
}

/* Quita la clave y devuelve su valor (movido). */
static inline lg_option_i64 lg_Map_Str_Int_remove(lg_Map_Str_Int *m, lg_str key) {
    lg_option_i64 r;
    memset(&r, 0, sizeof r);

    uint64_t h = lg_hash_mix(m->seed, lg_Map_Str_Int_hash(key));
    int64_t e = lg_Map_Str_Int_find(*m, key, h);
    if (e >= 0) {
        uint64_t mask = (uint64_t)m->icap - 1;
        uint64_t s = h & mask;
        while (m->idx[s] != e) s = (s + 1) & mask;
        m->idx[s] = -2;
        r.is_some = true;
        r.value = m->ents[e].val;
        lg_runtime_retire_id(&m->ents[e].value_id);
        lg_runtime_retire_id(&m->ents[e].key_id);
        lg_Map_Str_Int_dropk(&m->ents[e].key);
        m->ents[e].live = 0;
        m->len--;
    }
    return r;
}

static inline lg_list_owned_str lg_Map_Str_Int_keys(lg_Map_Str_Int m) {
    lg_Map_Str_Int_validate(&m);
    lg_list_owned_str r = { 0, 0, 0, 0 };
    for (int64_t i = 0; i < m.n; i++) {
        if (m.ents[i].live) lg_list_owned_str_push(&r, lg_Map_Str_Int_clonek(m.ents[i].key));
    }
    return r;
}

static inline lg_list_i64 lg_Map_Str_Int_values(lg_Map_Str_Int m) {
lg_Map_Str_Int_validate(&m);
lg_list_i64 r = { 0 };
for (int64_t i = 0; i < m.n; i++) {
if (m.ents[i].live) lg_list_i64_push(&r, lg_Map_Str_Int_clonev(m.ents[i].val));
}
return r;
}


static inline void lg_Map_Str_Int_clear(lg_Map_Str_Int *m) {
    lg_Map_Str_Int_validate(m);
    for (int64_t i = m->n; i-- > 0;) {
        if (m->ents[i].live) {
            lg_runtime_retire_id(&m->ents[i].value_id);
            lg_Map_Str_Int_dropv(&m->ents[i].val);
            lg_runtime_retire_id(&m->ents[i].key_id);
            lg_Map_Str_Int_dropk(&m->ents[i].key);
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

static inline void lg_drop_Map_Str_Int(lg_Map_Str_Int *v) {
    (void)value;
    for (int64_t i = value->n; i-- > 0;) {
        if (value->ents[i].live) {
            lg_runtime_retire_id(&value->ents[i].value_id);
            lg_runtime_retire_id(&value->ents[i].key_id);
            lg_owned_str_drop(&value->ents[i].key);
            value->ents[i].live = 0;
        }
    }
    lg_runtime_release_map_storage(value->ents, value->idx);
    value->ents = NULL; value->idx = NULL; value->n = 0; value->ecap = 0; value->icap = 0; value->len = 0;
}

static inline lg_Map_Str_Int lg_clone_Map_Str_Int(lg_Map_Str_Int v) {
    lg_Map_Str_Int r = lg_Map_Str_Int_new();
    for (int64_t i = 0; i < v.n; i++) {
        if (v.ents[i].live) lg_Map_Str_Int_set(&r, lg_Map_Str_Int_clonek(v.ents[i].key), lg_Map_Str_Int_clonev(v.ents[i].val));
    }
    return r;
}

typedef struct { lg_Map_Str_Int value; lg_owner_id owner; uint8_t active; } lg_owned_Map_Str_Int;
static inline void lg_owned_Map_Str_Int_validate(const lg_owned_Map_Str_Int *source) {
if (source == NULL || source->active > 1) lg_panic("estado de Map propietario invalido");
if (source->active) lg_Map_Str_Int_validate(&source->value);
else if (source->value.ents != NULL || source->value.idx != NULL || source->value.n != 0 || source->value.ecap != 0 || source->value.icap != 0 || source->value.len != 0 || source->value.seed != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic("Map inactivo conserva almacenamiento u OwnerId");
}
static inline lg_owned_Map_Str_Int lg_owned_Map_Str_Int_init(lg_Map_Str_Int value, uint32_t function, uint32_t index, uint32_t kind) {
lg_Map_Str_Int_validate(&value);
return (lg_owned_Map_Str_Int){ .value = value, .owner = { function, index, kind }, .active = 1 };
}
static inline lg_owned_Map_Str_Int lg_owned_Map_Str_Int_move(lg_owned_Map_Str_Int *source) {
lg_owned_Map_Str_Int_validate(source);
if (!source->active) lg_panic("transferencia de Map inactivo");
lg_owned_Map_Str_Int moved = *source;
*source = (lg_owned_Map_Str_Int){ 0 };
return moved;
}
static inline void lg_owned_Map_Str_Int_drop(lg_owned_Map_Str_Int *source) {
lg_owned_Map_Str_Int_validate(source);
if (source->active) {
lg_drop_Map_Str_Int(&source->value);
*source = (lg_owned_Map_Str_Int){ 0 };
}
}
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
int main(void);

int main(void) {
    lg_owned_list_i64 local_0 = {0};
    lg_owned_list_i64 local_1 = {0};
    int64_t local_2 = 0;
    lg_owned_str local_3 = {0};
    lg_owned_str local_4 = {0};
    int64_t local_5 = 0;
    lg_owned_str local_6 = {0};
    lg_owned_str local_7 = {0};
    int64_t local_8 = 0;
    lg_owned_str local_9 = {0};
    lg_owned_str local_10 = {0};
    int64_t local_11 = 0;
    lg_owned_str local_12 = {0};
    lg_owned_str local_13 = {0};
    lg_owned_Map_Str_Int local_14 = {0};
    lg_owned_Map_Str_Int local_15 = {0};
    lg_owned_str local_16 = {0};
    lg_owned_str local_17 = {0};
    int64_t local_18 = 0;
    lg_owned_str local_19 = {0};
    lg_owned_str local_20 = {0};
    lg_owned_str local_21 = {0};
    int64_t local_22 = 0;
    lg_owned_str local_23 = {0};
    lg_owned_str local_24 = {0};
    int64_t ssa_0 = 0;
    int64_t ssa_1 = 0;
    int64_t ssa_2 = 0;
    lg_owned_list_i64 ssa_3 = {0};
    lg_owned_list_i64 ssa_4 = {0};
    int64_t ssa_5 = 0;
    lg_option_i64 ssa_6 = {0};
    lg_unit ssa_8 = (lg_unit)0; (void)ssa_8;
    lg_unit ssa_10 = (lg_unit)0; (void)ssa_10;
    lg_owned_list_i64 ssa_11 = {0};
    int64_t ssa_12 = 0;
    lg_option_i64 ssa_13 = {0};
    lg_unit ssa_15 = (lg_unit)0; (void)ssa_15;
    lg_unit ssa_17 = (lg_unit)0; (void)ssa_17;
    lg_owned_list_i64 ssa_18 = {0};
    int64_t ssa_19 = 0;
    int64_t ssa_20 = 0;
    lg_option_i64 ssa_21 = {0};
    lg_unit ssa_23 = (lg_unit)0; (void)ssa_23;
    lg_unit ssa_25 = (lg_unit)0; (void)ssa_25;
    lg_owned_list_i64 ssa_26 = {0};
    int64_t ssa_27 = 0;
    lg_option_i64 ssa_28 = {0};
    lg_unit ssa_30 = (lg_unit)0; (void)ssa_30;
    lg_unit ssa_32 = (lg_unit)0; (void)ssa_32;
    lg_owned_Map_Str_Int ssa_33 = {0};
    lg_owned_Map_Str_Int ssa_34 = {0};
    int64_t ssa_36 = 0;
    lg_unit ssa_37 = (lg_unit)0; (void)ssa_37;
    lg_owned_Map_Str_Int ssa_38 = {0};
    lg_option_i64 ssa_40 = {0};
    lg_unit ssa_42 = (lg_unit)0; (void)ssa_42;
    lg_unit ssa_44 = (lg_unit)0; (void)ssa_44;
    lg_owned_Map_Str_Int ssa_45 = {0};
    lg_option_i64 ssa_47 = {0};
    lg_unit ssa_49 = (lg_unit)0; (void)ssa_49;
    lg_unit ssa_51 = (lg_unit)0; (void)ssa_51;
    goto vega_block_0;
vega_block_0: ;
    local_0 = lg_owned_list_i64_init(lg_list_i64_new(INT64_C(3)), 0u, 0u, 1u);
    ssa_0 = INT64_C(10);
    lg_list_i64_push(lg_owned_list_i64_mut(&local_0), ssa_0);
    ssa_1 = INT64_C(20);
    lg_list_i64_push(lg_owned_list_i64_mut(&local_0), ssa_1);
    ssa_2 = INT64_C(30);
    lg_list_i64_push(lg_owned_list_i64_mut(&local_0), ssa_2);
    lg_owned_list_i64 transfer_0 = lg_owned_list_i64_move(&local_0);
    local_1 = lg_owned_list_i64_move(&transfer_0);
    ssa_5 = INT64_C(0);
    ssa_6 = lg_list_i64_get(lg_owned_list_i64_borrow(&local_1), ssa_5);
    if (ssa_6.is_some) { local_2 = ssa_6.value; goto vega_block_2; }
    if (!ssa_6.is_some) goto vega_block_3;
    goto vega_block_4;
vega_block_1: ;
    ssa_12 = INT64_C(2);
    ssa_13 = lg_list_i64_get(lg_owned_list_i64_borrow(&local_1), ssa_12);
    if (ssa_13.is_some) { local_5 = ssa_13.value; goto vega_block_6; }
    if (!ssa_13.is_some) goto vega_block_7;
    goto vega_block_8;
vega_block_2: ;
    local_3 = lg_owned_str_init(lg_lit("\160\162\151\155\145\162\040\145\154\145\155\145\156\164\157\040\160\162\145\163\145\156\164\145", 24), 0u, 1u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_3));
    lg_owned_str_drop(&local_3);
    goto vega_block_1;
vega_block_3: ;
    local_4 = lg_owned_str_init(lg_lit("\146\165\145\162\141", 5), 0u, 2u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_4));
    lg_owned_str_drop(&local_4);
    goto vega_block_1;
vega_block_4: ;
    lg_owned_list_i64_drop(&local_1);
    lg_owned_list_i64_drop(&local_0);
    __builtin_unreachable();
vega_block_5: ;
    ssa_19 = INT64_C(1);
    if (__builtin_sub_overflow(INT64_C(0), ssa_19, &ssa_20)) lg_panic("desbordamiento aritmetico Int");
    ssa_21 = lg_list_i64_get(lg_owned_list_i64_borrow(&local_1), ssa_20);
    if (ssa_21.is_some) { local_8 = ssa_21.value; goto vega_block_10; }
    if (!ssa_21.is_some) goto vega_block_11;
    goto vega_block_12;
vega_block_6: ;
    local_6 = lg_owned_str_init(lg_lit("\164\145\162\143\145\162\040\145\154\145\155\145\156\164\157\040\160\162\145\163\145\156\164\145", 24), 0u, 3u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_6));
    lg_owned_str_drop(&local_6);
    goto vega_block_5;
vega_block_7: ;
    local_7 = lg_owned_str_init(lg_lit("\146\165\145\162\141", 5), 0u, 4u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_7));
    lg_owned_str_drop(&local_7);
    goto vega_block_5;
vega_block_8: ;
    lg_owned_list_i64_drop(&local_1);
    lg_owned_list_i64_drop(&local_0);
    __builtin_unreachable();
vega_block_9: ;
    ssa_27 = INT64_C(3);
    ssa_28 = lg_list_i64_get(lg_owned_list_i64_borrow(&local_1), ssa_27);
    if (ssa_28.is_some) { local_11 = ssa_28.value; goto vega_block_14; }
    if (!ssa_28.is_some) goto vega_block_15;
    goto vega_block_16;
vega_block_10: ;
    local_9 = lg_owned_str_init(lg_lit("\151\156\144\151\143\145\040\156\145\147\141\164\151\166\157\040\141\143\145\160\164\141\144\157", 24), 0u, 5u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_9));
    lg_owned_str_drop(&local_9);
    goto vega_block_9;
vega_block_11: ;
    local_10 = lg_owned_str_init(lg_lit("\151\156\144\151\143\145\040\156\145\147\141\164\151\166\157\040\163\145\147\165\162\157", 22), 0u, 6u, 1u);
    lg_print_str(lg_owned_str_borrow(&local_10));
    lg_owned_str_drop(&local_10);
    goto vega_block_9;
