use super::c_move_symbol;
use super::c_owned_drop;
use super::c_owned_type;
use super::emit_list_helpers_for_type;
use super::emit_owned_list_instance;
use super::is_supported_map;
use super::is_supported_recursive_list;
use super::list_storage_type_for_element;
use super::map_mangle;
use super::map_types;
use super::map_value_clone;
use super::map_value_drop;
use super::map_value_type;
use super::option_payload_type;
use super::option_type_name;
use super::type_mangle;
use super::BTreeSet;
use super::ResourceSsaModule;
use super::Type;
use super::MAP_TEMPLATE;

pub(super) fn emit_option_declaration(payload: &Type) -> Option<String> {
    if *payload == Type::I64 {
        return None;
    }
    let name = option_type_name(payload)?;
    let value = c_owned_type(payload, None)?;
    Some(format!(
        "typedef struct {{ bool is_some; {value} value; lg_owner_id owner; uint8_t active; }} {name};\n"
    ))
}

pub(super) fn emit_option_helpers(payload: &Type) -> Option<String> {
    if *payload == Type::I64 {
        return None;
    }
    let name = option_type_name(payload)?;
    let value = c_owned_type(payload, None)?;
    let drop_value = c_owned_drop(payload)
        .map(|drop| format!("{drop}(&source->value);"))
        .unwrap_or_else(|| "(void)source->value;".into());
    let unwrap_value = c_move_symbol(payload)
        .map(|movement| format!("{movement}(&source->value)"))
        .unwrap_or_else(|| "source->value".into());
    Some(format!(
        "static inline {name} {name}_move({name} *source) {{\n\
             if (source == NULL || source->active != 1) lg_panic(\"transferencia de Option inactivo\");\n\
             {name} moved = *source;\n\
             *source = ({name}){{ 0 }};\n\
             return moved;\n\
         }}\n\
         static inline void lg_drop_Option_{}({name} *source) {{\n\
             if (source == NULL || source->active > 1) lg_panic(\"estado Option invalido\");\n\
             if (source->active) {{\n\
                 if (source->is_some) {drop_value}\n\
                 *source = ({name}){{ 0 }};\n\
             }}\n\
         }}\n\
         static inline {value} {name}_unwrap({name} *source) {{\n\
             if (source == NULL || source->active != 1 || !source->is_some) lg_panic(\"unwrap sobre None\");\n\
             {value} result = {unwrap_value};\n\
             source->is_some = false;\n\
             return result;\n\
         }}\n",
        type_mangle(payload)?
    ))
}

pub(super) fn emit_map_instance(ty: &Type) -> String {
    let Some(mangle) = map_mangle(ty) else {
        return String::new();
    };
    let name = format!("lg_{mangle}");
    let (key_ty, value_ty) = map_types(ty).expect("supported Map has two arguments");
    let key = c_owned_type(key_ty, None).expect("supported key type has a C representation");
    let value = c_owned_type(value_ty, None).expect("supported value type has a C representation");
    let (key_view, key_view_body, hash, eq, drop_key, clone_key) = match key_ty {
        Type::I64 => (
            "int64_t",
            "return key;",
            "return lg_hash_int(key);",
            "return left == right;",
            "(void)key;",
            "return key;",
        ),
        Type::String => (
            "lg_str",
            "return lg_owned_str_borrow(&key);",
            "return lg_hash_str(key);",
            "return lg_str_eq(lg_owned_str_borrow(&left), right);",
            "lg_owned_str_drop(key);",
            "return lg_owned_str_clone_dynamic(&key);",
        ),
        _ => return String::new(),
    };
    let key_list =
        list_storage_type_for_element(key_ty).expect("supported Map key has a List representation");
    let option_type = option_type_name(value_ty).expect("supported Map value has Option type");
    let option_active_init = if *value_ty == Type::I64 {
        ""
    } else {
        "r.active = 1;"
    };
    let (value_drop, value_clone) = (
        map_value_drop(value_ty),
        map_value_clone(value_ty, "value").expect("supported Map value has clone semantics"),
    );
    let value_list = list_storage_type_for_element(value_ty)
        .expect("supported Map value has a List representation");
    let values_impl = format!(
        "static inline {value_list} {name}_values({name} m) {{\n\
         {name}_validate(&m);\n\
         {value_list} r = {{ 0 }};\n\
         for (int64_t i = 0; i < m.n; i++) {{\n\
             if (m.ents[i].live) {value_list}_push(&r, {name}_clonev(m.ents[i].val));\n\
         }}\n\
         return r;\n\
         }}\n"
    );
    let mut output = format!(
        "static inline {key_view} {name}_key_view({key} key) {{ {key_view_body} }}\n\
         static inline uint64_t {name}_hash({key_view} key) {{ {hash} }}\n\
         static inline bool {name}_eq({key} left, {key_view} right) {{ {eq} }}\n\
         static inline void {name}_dropk({key} *key) {{ {drop_key} }}\n\
         static inline {key} {name}_clonek({key} key) {{ {clone_key} }}\n\
         static inline void {name}_dropv({value} *value) {{ {value_drop} }}\n\
         static inline {value} {name}_clonev({value} value) {{ {value_clone} }}\n\
         "
    );
    output.push_str(
        &MAP_TEMPLATE
            .replace("@N@", &name)
            .replace("@M@", &mangle)
            .replace("@K@", &key)
            .replace("@KV@", key_view)
            .replace("@V@", &value)
            .replace("@OPT@", &option_type)
            .replace("@OPT_ACTIVE_INIT@", option_active_init)
            .replace("@LK@", &key_list)
            .replace("@VALUES_IMPL@", &values_impl),
    );
    output.push_str(&format!(
        "\ntypedef struct {{ {name} value; lg_owner_id owner; uint8_t active; }} lg_owned_{mangle};\n\
         static inline void lg_owned_{mangle}_validate(const lg_owned_{mangle} *source) {{\n\
             if (source == NULL || source->active > 1) lg_panic(\"estado de Map propietario invalido\");\n\
             if (source->active) {name}_validate(&source->value);\n\
             else if (source->value.ents != NULL || source->value.idx != NULL || source->value.n != 0 || source->value.ecap != 0 || source->value.icap != 0 || source->value.len != 0 || source->value.seed != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic(\"Map inactivo conserva almacenamiento u OwnerId\");\n\
         }}\n\
         static inline lg_owned_{mangle} lg_owned_{mangle}_init({name} value, uint32_t function, uint32_t index, uint32_t kind) {{\n\
             {name}_validate(&value);\n\
             return (lg_owned_{mangle}){{ .value = value, .owner = {{ function, index, kind }}, .active = 1 }};\n\
         }}\n\
         static inline lg_owned_{mangle} lg_owned_{mangle}_move(lg_owned_{mangle} *source) {{\n\
             lg_owned_{mangle}_validate(source);\n\
             if (!source->active) lg_panic(\"transferencia de Map inactivo\");\n\
             lg_owned_{mangle} moved = *source;\n\
             *source = (lg_owned_{mangle}){{ 0 }};\n\
             return moved;\n\
         }}\n\
         static inline void lg_owned_{mangle}_drop(lg_owned_{mangle} *source) {{\n\
             lg_owned_{mangle}_validate(source);\n\
             if (source->active) {{\n\
                 lg_drop_{mangle}(&source->value);\n\
                 *source = (lg_owned_{mangle}){{ 0 }};\n\
             }}\n\
         }}\n"
    ));
    output
}

pub(super) fn emit_map_helpers(resources: &ResourceSsaModule) -> String {
    pub(super) fn collect(ty: &Type, seen: &mut BTreeSet<Type>, output: &mut Vec<Type>) {
        if let Some((key, value)) = map_types(ty) {
            collect(key, seen, output);
            collect(value, seen, output);
            if is_supported_map(ty) && seen.insert(ty.clone()) {
                output.push(ty.clone());
            }
        } else if let Type::Vega { args, .. } = ty {
            for argument in args {
                collect(argument, seen, output);
            }
        }
    }

    let mut maps = Vec::new();
    let mut seen = BTreeSet::new();
    for function in &resources.functions {
        for value in &function.values {
            collect(&value.ty, &mut seen, &mut maps);
        }
        for (_, local_ty, _) in &function.locals {
            collect(local_ty, &mut seen, &mut maps);
        }
        collect(&function.return_type, &mut seen, &mut maps);
    }
    let mut output = String::new();
    let mut option_types = BTreeSet::new();
    let mut list_instances = BTreeSet::new();
    // Emit every concrete List instance used by the frontend, not only
    // auxiliary lists reachable through a Map. Nested lists need their own
    // storage, move, clone and recursive drop helpers as well.
    for function in &resources.functions {
        for value in &function.values {
            if is_supported_recursive_list(&value.ty) {
                emit_list_helpers_for_type(&value.ty, &mut list_instances, &mut output);
            }
        }
        for (_, local_ty, _) in &function.locals {
            if is_supported_recursive_list(local_ty) {
                emit_list_helpers_for_type(local_ty, &mut list_instances, &mut output);
            }
        }
        if is_supported_recursive_list(&function.return_type) {
            emit_list_helpers_for_type(&function.return_type, &mut list_instances, &mut output);
        }
    }
    for ty in maps {
        let value_ty = map_value_type(&ty).expect("supported Map has a value type");
        let (key_ty, _) = map_types(&ty).expect("supported Map has two arguments");
        emit_list_helpers_for_type(key_ty, &mut list_instances, &mut output);
        emit_list_helpers_for_type(value_ty, &mut list_instances, &mut output);
        if !matches!(value_ty, Type::I64 | Type::String) && list_instances.insert(value_ty.clone())
        {
            output.push_str(&emit_owned_list_instance(value_ty));
        }
        if *value_ty != Type::I64 && option_types.insert(value_ty.clone()) {
            output.push_str(
                &emit_option_declaration(value_ty)
                    .expect("supported Map value has an Option representation"),
            );
        }
        output.push_str(&emit_map_instance(&ty));
    }
    for function in &resources.functions {
        for value in &function.values {
            if let Some(payload) = option_payload_type(&value.ty) {
                if *payload != Type::I64 && option_types.insert(payload.clone()) {
                    if let Some(declaration) = emit_option_declaration(payload) {
                        output.push_str(&declaration);
                    }
                }
            }
        }
    }
    for value_ty in option_types {
        output.push_str(
            &emit_option_helpers(&value_ty)
                .expect("supported resource value has Option ownership helpers"),
        );
    }
    output
}
