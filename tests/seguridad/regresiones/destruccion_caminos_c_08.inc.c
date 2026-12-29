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
static inline void lg_drop_Envelope(lg_Envelope *value);
static inline void lg_drop_Item(lg_Item *value);
static inline void lg_drop_Request(lg_Request *value);
static inline void lg_drop_Envelope(lg_Envelope *value) {
    (void)v;
    lg_drop_Item(&value->f_item);
    lg_drop_List_Str(&value->f_tags);
}
static inline void lg_drop_Item(lg_Item *value) {
    (void)v;
    lg_owned_str_drop(&value->f_name);
    lg_owned_str_drop(&value->f_detail);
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
static inline lg_Error lg_move_Error(lg_Error *source) { if (source == NULL) lg_panic("move Error nulo"); lg_str_validate(source->msg); lg_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }
typedef struct { bool ok; union { lg_owned_str ok_v; lg_Error err_v; } as; } lg_Result_Str_Error;
static inline lg_Result_Str_Error lg_move_Result_Str_Error(lg_Result_Str_Error *source) { if (source == NULL) lg_panic("move Result nulo"); lg_Result_Str_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Result_Str_Error(lg_Result_Str_Error *value) {
    (void)v;
    if (value->ok) {
        lg_owned_str_drop(&value->as.ok_v);
    } else {
        lg_drop_Error(&value->as.err_v);
    }
    value->ok = false;
}
typedef struct { bool ok; union { lg_Item ok_v; lg_Error err_v; } as; } lg_Result_Item_Error;
static inline lg_Result_Item_Error lg_move_Result_Item_Error(lg_Result_Item_Error *source) { if (source == NULL) lg_panic("move Result nulo"); lg_Result_Item_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }
static inline void lg_drop_Result_Item_Error(lg_Result_Item_Error *value) {
    (void)v;
    if (value->ok) {
        lg_drop_Item(&value->as.ok_v);
    } else {
        lg_drop_Error(&value->as.err_v);
    }
    value->ok = false;
}
lg_Result_Item_Error vega_make(bool local_0);
lg_Result_Str_Error vega_use(bool local_0);
lg_owned_str vega_early(bool local_0);
int main(void);

lg_Result_Item_Error vega_make(bool local_0) {
    lg_owned_str local_1 = {0};
    lg_owned_str local_2 = {0};
    lg_Item local_3 = {0};
    lg_Result_Item_Error local_4 = {0};
    lg_owned_str local_5 = {0};
    lg_Error local_6 = {0};
    lg_Result_Item_Error local_7 = {0};
    bool ssa_0 = false;
    lg_Item ssa_3 = {0};
    lg_Result_Item_Error ssa_4 = {0};
    lg_Error ssa_6 = {0};
    lg_Result_Item_Error ssa_7 = {0};
    goto vega_block_0;
vega_block_0: ;
    ssa_0 = local_0;
    if (ssa_0) goto vega_block_2; else goto vega_block_3;
vega_block_1: ;
    local_5 = lg_owned_str_init(lg_lit("\146\141\151\154\145\144", 6), 0u, 4u, 1u);
    local_6 = lg_error(lg_clone_str(lg_owned_str_borrow(&local_5)));
    local_7 = (lg_Result_Item_Error){ .ok = false, .as = { .err_v = lg_move_Error(&local_6) } };
    lg_drop_Error(&local_6);
    lg_owned_str_drop(&local_5);
    return lg_move_Result_Item_Error(&local_7);
vega_block_2: ;
    local_1 = lg_owned_str_init(lg_lit("\162\145\141\144\171", 5), 0u, 0u, 1u);
    local_2 = lg_owned_str_init(lg_lit("\156\145\163\164\145\144", 6), 0u, 1u, 1u);
    if (!local_1.active) lg_panic("Resource SSA MoveOwner: slot local_1 inactivo");
    if (!local_2.active) lg_panic("Resource SSA MoveOwner: slot local_2 inactivo");
    local_3 = (lg_Item){ .f_name = lg_owned_str_move(&local_1), .f_detail = lg_owned_str_move(&local_2) };
    local_4 = (lg_Result_Item_Error){ .ok = true, .as = { .ok_v = lg_move_Item(&local_3) } };
    lg_drop_Item(&local_3);
    lg_owned_str_drop(&local_2);
    lg_owned_str_drop(&local_1);
    return lg_move_Result_Item_Error(&local_4);
vega_block_3: ;
    goto vega_block_1;
    (void)local_0;
    (void)local_1;
    (void)local_2;
    (void)local_3;
    (void)local_4;
    (void)local_5;
    (void)local_6;
    (void)local_7;
    (void)ssa_0;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_6;
    (void)ssa_7;
}

lg_Result_Str_Error vega_use(bool local_0) {
    lg_Result_Item_Error local_1 = {0};
    lg_Item local_2 = {0};
    lg_Item local_3 = {0};
    lg_owned_str local_4 = {0};
    lg_Result_Str_Error local_5 = {0};
    bool ssa_0 = false;
    lg_Result_Item_Error ssa_1 = {0};
    lg_Item ssa_2 = {0};
    lg_Item ssa_3 = {0};
    lg_owned_str ssa_4 = {0};
    lg_owned_str ssa_5 = {0};
    lg_Result_Str_Error ssa_6 = {0};
    lg_Result_Item_Error try_result_0 = {0};
    goto vega_block_0;
vega_block_0: ;
    ssa_0 = local_0;
    local_1 = vega_make(ssa_0);
    try_result_0 = lg_move_Result_Item_Error(&local_1);
    if (!try_result_0.ok) goto vega_block_2;
    local_2 = lg_move_Item(&try_result_0.as.ok_v);
    lg_drop_Result_Item_Error(&try_result_0);
    goto vega_block_1;
vega_block_1: ;
    lg_drop_Result_Item_Error(&local_1);
    lg_Item transfer_0 = lg_move_Item(&local_2);
    local_3 = lg_move_Item(&transfer_0);
    ssa_4 = lg_owned_str_move(&local_3.f_name);
    lg_owned_str transfer_1 = lg_owned_str_move(&ssa_4);
    local_4 = lg_owned_str_move(&transfer_1);
    if (!local_4.active) lg_panic("Resource SSA MoveOwner en use: slot local_4 inactivo");
    ssa_5 = lg_owned_str_move(&local_4);
    local_5 = (lg_Result_Str_Error){ .ok = true, .as = { .ok_v = lg_owned_str_move(&ssa_5) } };
    lg_drop_Item(&local_3);
    lg_drop_Item(&local_2);
    lg_owned_str_drop(&local_4);
    return lg_move_Result_Str_Error(&local_5);
vega_block_2: ;
    lg_drop_Result_Item_Error(&local_1);
    if (try_result_0.ok) lg_panic("propagación desde Result::Ok");
    lg_Error propagated_error_2 = lg_move_Error(&try_result_0.as.err_v);
    lg_drop_Result_Item_Error(&try_result_0);
    return (lg_Result_Str_Error){ .ok = false, .as = { .err_v = propagated_error_2 } };
    (void)local_0;
    (void)local_1;
    (void)local_2;
    (void)local_3;
    (void)local_4;
    (void)local_5;
    (void)ssa_0;
    (void)ssa_1;
    (void)ssa_2;
    (void)ssa_3;
    (void)ssa_4;
    (void)ssa_5;
    (void)ssa_6;
}

lg_owned_str vega_early(bool local_0) {
    lg_owned_str local_1 = {0};
    lg_owned_str local_2 = {0};
    lg_owned_str local_3 = {0};
    bool ssa_1 = false;
    lg_owned_str ssa_2 = {0};
    goto vega_block_0;
vega_block_0: ;
    local_1 = lg_owned_str_init(lg_lit("\145\141\162\154\171", 5), 2u, 0u, 1u);
    if (!local_1.active) lg_panic("Resource SSA MoveOwner: slot local_1 inactivo");
    lg_owned_str transfer_0 = lg_owned_str_move(&local_1);
    local_2 = lg_owned_str_move(&transfer_0);
    ssa_1 = local_0;
    if (ssa_1) goto vega_block_2; else goto vega_block_3;
vega_block_1: ;
    lg_owned_str_drop(&local_2);
    lg_owned_str_drop(&local_1);
    local_3 = lg_owned_str_init(lg_lit("\146\141\154\154\142\141\143\153", 8), 2u, 1u, 1u);
    if (!local_3.active) lg_panic("Resource SSA MoveOwner: slot local_3 inactivo");
    return lg_owned_str_move(&local_3);
vega_block_2: ;
    lg_owned_str_drop(&local_1);
    if (!local_2.active) lg_panic("Resource SSA MoveOwner en early: slot local_2 inactivo");
    ssa_2 = lg_owned_str_move(&local_2);
    return lg_owned_str_move(&ssa_2);
vega_block_3: ;
    goto vega_block_1;
    (void)local_0;
    (void)local_1;
    (void)local_2;
    (void)local_3;
    (void)ssa_1;
    (void)ssa_2;
}

