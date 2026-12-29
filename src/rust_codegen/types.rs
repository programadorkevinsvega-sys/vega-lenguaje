use crate::ast::TypeRef;

pub(super) fn type_contains_view(ty: &TypeRef) -> bool {
    ty.name == "str" || ty.name == "Slice" || ty.args.iter().any(type_contains_view)
}

pub(super) fn is_supported_abi_type(ty: &TypeRef, opaque_types: &[String]) -> bool {
    match ty.name.as_str() {
        "Result" => {
            ty.args.len() == 2
                && ty.args.iter().all(|argument| !type_contains_view(argument))
                && is_supported_abi_type(&ty.args[0], opaque_types)
                && is_supported_abi_type(&ty.args[1], opaque_types)
        }
        "String" | "str" => ty.args.is_empty(),
        "Int" | "Int32" | "Int64" | "UInt" | "UInt32" | "UInt64" | "Float" | "Float32"
        | "Float64" | "Bool" | "Unit" => ty.args.is_empty(),
        _ => ty.args.is_empty() && opaque_types.iter().any(|opaque| opaque == &ty.name),
    }
}

pub(super) fn plain_type(name: &str) -> TypeRef {
    TypeRef {
        name: name.to_string(),
        args: Vec::new(),
    }
}

pub(super) fn is_copy_type(ty: &TypeRef) -> bool {
    ty.args.is_empty()
        && matches!(
            ty.name.as_str(),
            "Int"
                | "Int8"
                | "Int16"
                | "Int32"
                | "Int64"
                | "UInt"
                | "UInt8"
                | "UInt16"
                | "UInt32"
                | "UInt64"
                | "Float"
                | "Float32"
                | "Float64"
                | "Bool"
                | "Char"
                | "Unit"
        )
}

pub(super) fn rust_type(ty: &TypeRef, opaque_types: &[String]) -> Result<String, String> {
    if ty.name == "Result" {
        if ty.args.len() != 2 || !is_supported_abi_type(ty, opaque_types) {
            return Err("Result Rust requiere exactamente dos tipos admitidos".to_string());
        }
        return Ok(format!(
            "Result<{}, {}>",
            rust_type(&ty.args[0], opaque_types)?,
            rust_type(&ty.args[1], opaque_types)?
        ));
    }
    if !ty.args.is_empty() {
        return Err(format!(
            "el tipo genérico Rust {} no está soportado",
            ty.name
        ));
    }
    match ty.name.as_str() {
        "Int" | "Int64" => Ok("i64".to_string()),
        "Int32" => Ok("i32".to_string()),
        "UInt" | "UInt64" => Ok("u64".to_string()),
        "UInt32" => Ok("u32".to_string()),
        "Float" | "Float64" => Ok("f64".to_string()),
        "Float32" => Ok("f32".to_string()),
        "Bool" => Ok("bool".to_string()),
        "Char" => Ok("char".to_string()),
        "Unit" => Ok("()".to_string()),
        "String" => Ok("String".to_string()),
        "str" => Ok("&str".to_string()),
        name if opaque_types.iter().any(|opaque| opaque == name) => Ok(rust_path(name)),
        name if name.contains('.') => Err(format!(
            "el tipo externo {} no fue declarado como opaco en extern Rust",
            name
        )),
        name if is_rust_ident(name) => Ok(name.to_string()),
        _ => Err(format!(
            "no se puede representar {} en el backend Rust",
            ty.name
        )),
    }
}

pub(super) fn rust_path(path: &str) -> String {
    path.split('.')
        .map(rust_ident)
        .collect::<Vec<_>>()
        .join("::")
}

pub(super) fn is_rust_ident(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

pub(super) fn rust_ident(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
        "return", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
        "while", "async", "await", "dyn",
    ];
    if KEYWORDS.contains(&name) {
        format!("r#{}", name)
    } else {
        name.to_string()
    }
}
