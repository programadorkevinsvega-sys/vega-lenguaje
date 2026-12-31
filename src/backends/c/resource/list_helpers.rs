use super::c_owned_drop;
use super::c_owned_type;
use super::is_list_i64;
use super::is_list_string;
use super::is_nominal_owned_type;
use super::is_supported_list;
use super::is_supported_map;
use super::list_element_type;
use super::list_storage_type;
use super::map_mangle;
use super::map_types;
use super::owned_list_type;
use super::type_mangle;
use super::BTreeSet;
use super::Type;

pub(super) fn map_value_drop(ty: &Type) -> String {
    if *ty == Type::String {
        return "lg_owned_str_drop(value);".into();
    }
    c_owned_drop(ty)
        .map(|drop| format!("{drop}(value);"))
        .unwrap_or_else(|| "(void)value;".into())
}

pub(super) fn map_value_clone(ty: &Type, value: &str) -> Option<String> {
    match ty {
        Type::I64 | Type::Bool => Some(format!("return {value};")),
        Type::String => Some(format!("return lg_owned_str_clone_dynamic(&{value});")),
        ty if is_list_i64(ty) => Some(format!(
            "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
             return lg_owned_list_i64_init(lg_list_i64_clone(lg_owned_list_i64_borrow(&{value})), owner.function, owner.index, owner.kind);"
        )),
        ty if is_list_string(ty) => Some(format!(
            "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
             return lg_owned_list_owned_str_init(lg_list_owned_str_clone_dynamic(lg_owned_list_owned_str_borrow(&{value})), owner.function, owner.index, owner.kind);"
        )),
        ty if is_supported_list(ty) => {
            let storage = list_storage_type(ty)?;
            let owned = owned_list_type(ty)?;
            Some(format!(
                "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
                 return {owned}_init({storage}_clone({owned}_borrow(&{value})), owner.function, owner.index, owner.kind);"
            ))
        }
        ty if is_supported_map(ty) => {
            let mangle = map_mangle(ty)?;
            Some(format!(
                "lg_owner_id owner = lg_dynamic_owner_id_next();\n\
                 return lg_owned_{mangle}_init(lg_clone_{mangle}({value}.value), owner.function, owner.index, owner.kind);"
            ))
        }
        _ => None,
    }
}

pub(super) fn list_storage_type_for_element(element: &Type) -> Option<String> {
    if *element == Type::I64 {
        Some("lg_list_i64".into())
    } else if *element == Type::String {
        Some("lg_list_owned_str".into())
    } else {
        Some(format!("lg_list_{}", type_mangle(element)?))
    }
}

pub(super) fn list_element_validation(ty: &Type, value: &str) -> String {
    let validation = if *ty == Type::String {
        Some(format!("lg_owned_str_validate(&{value});"))
    } else if is_supported_map(ty) {
        map_mangle(ty).map(|name| format!("lg_owned_{name}_validate(&{value});"))
    } else if is_supported_list(ty) {
        owned_list_type(ty).map(|name| format!("{name}_validate(&{value});"))
    } else {
        None
    };
    validation.unwrap_or_default()
}

pub(super) fn emit_owned_list_instance(element: &Type) -> String {
    if matches!(element, Type::I64 | Type::String) {
        return String::new();
    }
    let Some(suffix) = type_mangle(element) else {
        return String::new();
    };
    let Some(element_c) = c_owned_type(element, None) else {
        return String::new();
    };
    let Some(clone_body) = map_value_clone(element, "value").or_else(|| {
        is_nominal_owned_type(element).then(|| {
            format!(
                "(void)value; lg_panic(\"clonación de tipo propietario no soportada\"); return ({element_c}){{ 0 }};"
            )
        })
    }) else {
        return String::new();
    };
    let Some(storage_drop) = c_owned_drop(element) else {
        if !matches!(element, Type::Bool) {
            return String::new();
        }
        return emit_owned_list_instance_body(
            element,
            &suffix,
            &element_c,
            &clone_body,
            "(void)list->ptr[i];",
        );
    };
    emit_owned_list_instance_body(
        element,
        &suffix,
        &element_c,
        &clone_body,
        &format!("{storage_drop}(&list->ptr[i]);"),
    )
}

pub(super) fn emit_owned_list_instance_body(
    element: &Type,
    suffix: &str,
    element_c: &str,
    clone_body: &str,
    element_drop: &str,
) -> String {
    let list = format!("lg_list_{suffix}");
    let view = format!("{list}_view");
    let owned = format!("lg_owned_list_{suffix}");
    let validate_element = list_element_validation(element, "list->ptr[i]");
    let validate_value = list_element_validation(element, "value");
    let clone_element = format!("{list}_clone_element");
    format!(
        "typedef struct {{ {element_c} *ptr; uint64_t *ids; int64_t len; int64_t cap; }} {list};\n\
         typedef struct {{ const {element_c} *ptr; int64_t len; }} {view};\n\
         /* Validacion estructural O(1); los slots se validan al consumirlos. */\n\
         static inline void {list}_validate(const {list} *list) {{\n\
             if (list == NULL || list->len < 0 || list->cap < 0 || list->len > list->cap) lg_panic(\"estado {list} invalido\");\n\
             if (list->cap == 0) {{ if (list->len != 0 || list->ptr != NULL || list->ids != NULL) lg_panic(\"buffer {list} invalido\"); return; }}\n\
             if (list->ptr == NULL || list->ids == NULL) lg_panic(\"buffer {list} ausente\");\n\
             /* Los slots se comprueban al consumirlos, no en cada push/reserve. */\n\
         }}\n\
         static inline void {list}_view_validate({view} view) {{ if (view.len < 0 || (view.len > 0 && view.ptr == NULL)) lg_panic(\"vista {list} invalida\"); }}\n\
         static inline bool {list}_reserve({list} *l, int64_t requested) {{\n\
             {list}_validate(l);\n\
             if (requested < 0) lg_panic(\"capacidad {list} fuera de rango\");\n\
             if (requested <= l->cap) return true;\n\
             int64_t capacity = l->cap > 0 ? l->cap : 4;\n\
             while (capacity < requested) {{ if (capacity > INT64_MAX / 2) {{ capacity = requested; break; }} capacity *= 2; }}\n\
             if ((uint64_t)capacity > SIZE_MAX / sizeof({element_c}) || (uint64_t)capacity > SIZE_MAX / sizeof(uint64_t)) lg_panic(\"tamaño {list} fuera de rango\");\n\
             {element_c} *values = lg_runtime_realloc(l->ptr, (size_t)capacity * sizeof({element_c}));\n\
             l->ptr = values;\n\
             uint64_t *ids = lg_try_alloc((size_t)capacity * sizeof(uint64_t));\n\
             if (ids == NULL) return false;\n\
             if (l->len > 0) memcpy(ids, l->ids, (size_t)l->len * sizeof(uint64_t));\n\
             lg_runtime_free(l->ids);\n\
             l->ids = ids; l->cap = capacity; return true;\n\
         }}\n\
         static inline void {list}_push({list} *list, {element_c} value) {{\n\
             {list}_validate(list);\n\
             {validate_value}\n\
             if (list->len == INT64_MAX || !{list}_reserve(list, list->len + 1)) lg_panic(\"sin memoria para {list}\");\n\
             list->ptr[list->len] = value; list->ids[list->len] = lg_dynamic_id_next(); list->len++;\n\
         }}\n\
         static inline {element_c} {clone_element}({element_c} value) {{ {clone_body} }}\n\
         static inline {list} {list}_clone({view} source) {{\n\
             {list}_view_validate(source); {list} result = {{ 0 }};\n\
             for (int64_t i = 0; i < source.len; i++) {list}_push(&result, {clone_element}(source.ptr[i]));\n\
             return result;\n\
         }}\n\
         static inline {list} {list}_new(int64_t capacity) {{\n\
             if (capacity < 0) lg_panic(\"capacidad {list} negativa\");\n\
             {list} result = {{ 0 }};\n\
             if (!{list}_reserve(&result, capacity)) lg_panic(\"sin memoria para {list}\");\n\
             return result;\n\
         }}\n\
         static inline void {list}_clear({list} *list) {{\n\
             {list}_validate(list);\n\
             for (int64_t i = list->len; i-- > 0;) {{ {validate_element} lg_runtime_retire_id(&list->ids[i]); {element_drop} }}\n\
             list->len = 0;\n\
         }}\n\
         static inline void {list}_drop({list} *list) {{\n\
             {list}_validate(list);\n\
             for (int64_t i = list->len; i-- > 0;) {{ {validate_element} lg_runtime_retire_id(&list->ids[i]); {element_drop} }}\n\
             lg_runtime_release_list_storage(list->ptr, list->ids); *list = ({list}){{ 0 }};\n\
         }}\n\
         static inline void lg_drop_List_{suffix}({list} *v) {{ {list}_drop(v); }}\n\
         typedef struct {{ {list} value; lg_owner_id owner; uint8_t active; }} {owned};\n\
         static inline void {owned}_validate(const {owned} *source) {{\n\
             if (source == NULL || source->active > 1) lg_panic(\"estado {owned} invalido\");\n\
             if (source->active) {list}_validate(&source->value);\n\
             else if (source->value.ptr != NULL || source->value.ids != NULL || source->value.len != 0 || source->value.cap != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic(\"{owned} inactivo conserva almacenamiento u OwnerId\");\n\
         }}\n\
         static inline {owned} {owned}_init({list} value, uint32_t function, uint32_t index, uint32_t kind) {{ {list}_validate(&value); return ({owned}){{ .value = value, .owner = {{ function, index, kind }}, .active = 1 }}; }}\n\
         static inline {owned} {owned}_move({owned} *source) {{ {owned}_validate(source); if (!source->active) lg_panic(\"transferencia de {owned} inactivo\"); {owned} moved = *source; *source = ({owned}){{ 0 }}; return moved; }}\n\
         static inline {view} {owned}_borrow(const {owned} *source) {{ {owned}_validate(source); if (!source->active) lg_panic(\"prestamo de {owned} inactivo\"); return ({view}){{ .ptr = source->value.ptr, .len = source->value.len }}; }}\n\
         static inline {list} *{owned}_mut({owned} *source) {{ {owned}_validate(source); if (!source->active) lg_panic(\"mutacion de {owned} inactivo\"); return &source->value; }}\n\
         static inline void {owned}_drop({owned} *source) {{ {owned}_validate(source); if (source->active) {{ lg_drop_List_{suffix}(&source->value); source->owner = (lg_owner_id){{ 0, 0, 0 }}; source->active = 0; }} }}\n\
         "
    )
}

pub(super) fn emit_list_helpers_for_type(
    ty: &Type,
    seen: &mut BTreeSet<Type>,
    output: &mut String,
) {
    if let Some(element) = list_element_type(ty) {
        emit_list_helpers_for_type(element, seen, output);
        if is_supported_list(ty) && seen.insert(element.clone()) {
            output.push_str(&emit_owned_list_instance(element));
        }
    } else if let Some((key, value)) = map_types(ty) {
        emit_list_helpers_for_type(key, seen, output);
        emit_list_helpers_for_type(value, seen, output);
    }
}
