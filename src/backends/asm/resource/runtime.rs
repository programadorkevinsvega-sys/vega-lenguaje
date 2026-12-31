use super::imports::{
    clone_runtime_name, drop_body_for_layout, drop_runtime_name, is_map_i64_i64, is_owner_type,
    is_supported_list_type, is_supported_map_type, layout_type, layout_words, list_element_type,
    list_runtime_name, list_type_for, map_runtime_name, map_types, record_bytes, record_words,
    type_from_layout, BTreeMap, LayoutType, Type, STRUCT_HEADER_WORDS,
};

pub(super) fn map_i64_runtime() -> &'static str {
    concat!(
        include_str!("runtime/templates/map_i64_01.s"),
        include_str!("runtime/templates/map_i64_02.s"),
        include_str!("runtime/templates/map_i64_at.s"),
        include_str!("runtime/templates/map_i64_clone.s"),
    )
}
pub(super) fn map_i64_projection_runtime() -> &'static str {
    concat!(
        include_str!("runtime/templates/map_i64_projection_01.s"),
        include_str!("runtime/templates/map_i64_projection_02.s"),
    )
}

pub(super) fn string_runtime() -> &'static str {
    include_str!("runtime/templates/string_runtime.s")
}

pub(super) fn struct_drop_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let layout = layout_type(ty)?;
    let crate::drop_glue::DropGlueBody::Struct { fields } = drop_body_for_layout(&layout, plans)?
    else {
        return None;
    };
    let width = layout_words(&layout, plans)?;
    let name = drop_runtime_name(ty)?;
    let mut body = format!(
        ".type {name}, @function\n{name}:\n    pushq %rbp\n    movq %rsp, %rbp\n    subq $16, %rsp\n    movq %rdi, -8(%rbp)\n    cmpq $1, 24(%rdi)\n    jne .Lvega_string_invalid_owner\n"
    );
    let mut offset = STRUCT_HEADER_WORDS;
    for field in fields {
        let field_ty = type_from_layout(&field.ty)?;
        if let Some(drop) = drop_runtime_name(&field_ty) {
            body.push_str(&format!(
                "    movq -8(%rbp), %r10\n    leaq {}(%r10), %rdi\n    call {drop}\n",
                offset * 8
            ));
        }
        offset = offset.checked_add(layout_words(&field.ty, plans)?)?;
    }
    body.push_str("    movq -8(%rbp), %r10\n");
    for index in 0..width {
        body.push_str(&format!("    movq $0, {}(%r10)\n", index * 8));
    }
    body.push_str("    leave\n    ret\n");
    body.push_str(&format!(".size {name}, .-{name}\n"));
    Some(body)
}

pub(super) fn list_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let element = list_element_type(ty)?;
    if !is_supported_list_type(ty) {
        return None;
    }
    let name = list_runtime_name(ty)?;
    let size = record_bytes(element, plans)?;
    let words = record_words(element, plans)?;
    let owned = is_owner_type(element);
    let temp_offset = size + 64;
    let move_clear = if owned {
        format!(
            "    movq -16(%rbp), %rdi\n    movq ${words}, %rcx\n    xorl %eax, %eax\n    rep stosq\n"
        )
    } else {
        String::new()
    };
    let clone_element = if let Some(symbol) = clone_runtime_name(element) {
        format!("    call {symbol}\n")
    } else {
        format!(
            "    movq -16(%rbp), %rsi\n    leaq -{temp_offset}(%rbp), %rdi\n    movq ${size}, %rcx\n    rep movsb\n"
        )
    };
    let clear_element_drop = drop_runtime_name(element)
        .filter(|_| is_owner_type(element))
        .map(|symbol| format!("    movq %rax, %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let mut output = format!(
        include_str!("runtime/templates/list_base.tmpl"),
        name = name,
        size = size,
        words = words,
        move_clear = move_clear,
        clone_element = clone_element,
        max_capacity = 0x7fffffffffffffffu64 / size as u64,
        temp_bytes = size,
        temp_offset = temp_offset,
    );
    if *element != Type::I64 {
        let clear_body = format!(
            include_str!("runtime/templates/list_clear.tmpl"),
            name = name,
            size = size,
            words = words,
            clear_element_drop = clear_element_drop,
        );
        output.push_str(&clear_body);
        let drop_body = format!(
            include_str!("runtime/templates/list_drop.tmpl"),
            name = name,
            size = size,
            words = words,
            drop_body = drop_runtime_name(element)
                .map(|symbol| format!("    movq %rax, %rdi\n    call {symbol}\n"))
                .unwrap_or_default(),
        );
        output.push_str(&drop_body);
    }
    Some(output)
}

pub(super) fn map_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let (key_type, value_type) = map_types(ty)?;
    if !is_supported_map_type(ty) || is_map_i64_i64(ty) {
        return None;
    }
    let name = map_runtime_name(ty)?;
    let key_bytes = record_bytes(key_type, plans)?;
    let value_bytes = record_bytes(value_type, plans)?;
    let value_words = record_words(value_type, plans)?;
    let key_offset = 128usize;
    let value_offset = key_offset + key_bytes + value_bytes + 8;
    let clone_stack = (value_offset + value_bytes + 64).div_ceil(16) * 16;
    let option_words = value_words + 1;
    let key_move_clear = if is_owner_type(key_type) {
        format!(
            "    movq -16(%rbp), %rdi\n    movq ${}, %rcx\n    xorl %eax, %eax\n    rep stosq\n",
            record_words(key_type, plans)?
        )
    } else {
        String::new()
    };
    let value_move_clear = if is_owner_type(value_type) {
        format!("    movq -24(%rbp), %rdi\n    movq ${value_words}, %rcx\n    xorl %eax, %eax\n    rep stosq\n")
    } else {
        String::new()
    };
    let clone_key_for_copy = if let Some(symbol) = clone_runtime_name(key_type) {
        format!(
            "    movq 40(%r10), %rdi\n    leaq -{key_offset}(%rbp), %rsi\n    movq -24(%rbp), %rdx\n    movq -32(%rbp), %rcx\n    movq -40(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq 40(%r10), %rsi\n    leaq -{key_offset}(%rbp), %rdi\n    movq ${key_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let clone_value_for_copy = if let Some(symbol) = clone_runtime_name(value_type) {
        format!(
            "    movq -56(%rbp), %r10\n    movq 48(%r10), %rdi\n    leaq -{value_offset}(%rbp), %rsi\n    movq -24(%rbp), %rdx\n    movq -32(%rbp), %rcx\n    movq -40(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq -56(%rbp), %r10\n    movq 48(%r10), %rsi\n    leaq -{value_offset}(%rbp), %rdi\n    movq ${value_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let clone_get_value = if let Some(symbol) = clone_runtime_name(value_type) {
        format!(
            "    movq 48(%r10), %rdi\n    leaq 8(%r11), %rsi\n    movq -32(%rbp), %rdx\n    movq -40(%rbp), %rcx\n    movq -48(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq 48(%r10), %rsi\n    leaq 8(%r11), %rdi\n    movq ${value_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let key_drop_incoming = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq -16(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let value_drop_stored = drop_runtime_name(value_type)
        .map(|symbol| format!("    movq 48(%r10), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let key_drop_stored = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq 40(%r10), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let value_drop_clear = drop_runtime_name(value_type)
        .map(|symbol| format!("    movq -48(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let key_drop_clear = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq -40(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let hash_body = if *key_type == Type::I64 {
        include_str!("runtime/templates/map_hash_i64.tmpl")
    } else {
        include_str!("runtime/templates/map_hash_string.tmpl")
    };
    let eq_body = if *key_type == Type::I64 {
        "    movq (%rdi), %rax\n    cmpq (%rsi), %rax\n    sete %al\n    movzbq %al, %rax\n    ret\n".to_string()
    } else {
        include_str!("runtime/templates/map_eq_string.tmpl").to_string()
    };
    let projection_list_key = list_type_for(key_type);
    let projection_list_value = list_type_for(value_type);
    let option_clear = (0..option_words)
        .map(|word| format!("    movq $0, {}(%r11)\n", word * 8))
        .collect::<String>();
    let key_move_clear_set = if is_owner_type(key_type) {
        key_move_clear.clone()
    } else {
        String::new()
    };
    let value_move_clear_set = value_move_clear.clone();
    let mut output = format!(
        include_str!("runtime/templates/map_init_find.tmpl"),
        name = name,
        hash_body = hash_body.replace("@NAME@", &name),
        eq_body = eq_body.replace("@NAME@", &name),
    );
    output = output.replace("@NAME@", &name);
    output.push_str(&format!(
        include_str!("runtime/templates/map_resize_set.tmpl"),
        name = name,
        key_bytes = key_bytes,
        value_bytes = value_bytes,
        key_move_clear_set = key_move_clear_set,
        value_move_clear_set = value_move_clear_set,
        key_drop_incoming = key_drop_incoming,
        value_drop_stored = value_drop_stored,
    ));
    output.push_str(&format!(
        include_str!("runtime/templates/map_access_drop_project.tmpl"),
        name = name,
        value_bytes = value_bytes,
        key_drop_clear = key_drop_clear,
        value_drop_clear = value_drop_clear,
        key_drop_stored = key_drop_stored,
        option_clear = option_clear,
        clone_get_value = clone_get_value,
        key_list_name = list_runtime_name(&projection_list_key)?,
        value_list_name = list_runtime_name(&projection_list_value)?,
    ));
    output.push_str(&format!(
        include_str!("runtime/templates/map_clone.tmpl"),
        name = name,
        clone_stack = clone_stack,
        key_offset = key_offset,
        value_offset = value_offset,
        clone_key_for_copy = clone_key_for_copy,
        clone_value_for_copy = clone_value_for_copy,
    ));
    output = output.replace("@NAME@", &name);
    Some(output)
}
