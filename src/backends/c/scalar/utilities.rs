use super::*;

pub(super) fn c_scalar_type(ty: &crate::verified_ir::Type) -> Option<&'static str> {
    match ty {
        crate::verified_ir::Type::I64 => Some("int64_t"),
        crate::verified_ir::Type::Bool => Some("bool"),
        crate::verified_ir::Type::Unit => Some("void"),
        _ => None,
    }
}

pub(super) fn is_upper(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_uppercase())
}

pub(super) fn describe(t: &TypeRef) -> String {
    if t.args.is_empty() {
        t.name.clone()
    } else {
        let parts: Vec<String> = t.args.iter().map(describe).collect();
        format!("{}[{}]", t.name, parts.join(", "))
    }
}

pub(super) fn mangle(t: &Ty) -> String {
    match t {
        Ty::Int => "Int".to_string(),
        Ty::Float => "Float".to_string(),
        Ty::Bool => "Bool".to_string(),
        Ty::Str => "Str".to_string(),
        Ty::Unit => "Unit".to_string(),
        Ty::Error => "Error".to_string(),
        Ty::Struct(n) | Ty::Enum(n) => c_ident(n),
        Ty::Option(i) => format!("Option_{}", mangle(i)),
        Ty::List(i) => format!("List_{}", mangle(i)),
        Ty::Map(k, v) => format!("Map_{}_{}", mangle(k), mangle(v)),
        Ty::Handle(n) | Ty::ExternHandle(n) => c_ident(n),
        Ty::Result(a, b) => format!("Result_{}_{}", mangle(a), mangle(b)),
    }
}

/// Literal de texto C: `lg_lit("...", n)` con escapes en octal.
pub(super) fn c_str(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            32..=126 if b != b'?' => out.push(b as char),
            _ => out.push_str(&format!("\\{:03o}", b)),
        }
    }
    format!("lg_lit(\"{}\", {})", out, s.len())
}

pub(super) fn c_ident(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() {
                out.push('_');
            }
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "_".to_string()
    } else {
        out
    }
}

pub(super) fn c_type_name(n: &str) -> String {
    format!("lg_{}", c_ident(n))
}

pub(super) fn ffi_symbol(module: &str, receiver: Option<&str>, name: &str) -> String {
    match receiver {
        Some(ty) => {
            let simple = ty.rsplit('.').next().unwrap_or(ty);
            format!(
                "vega_{}_{}_{}",
                c_ident(module),
                c_ident(simple),
                c_ident(name)
            )
        }
        None => format!("vega_{}_{}", c_ident(module), c_ident(name)),
    }
}

pub(super) fn c_name_of(f: &FnDecl, owner: Option<&str>, suffix: Option<&str>) -> String {
    match (owner, suffix) {
        (None, _) => format!("lg_{}", f.name),
        (Some(o), Some(s)) => format!("lg_{}_{}_{}", o, f.name, s),
        (Some(o), None) => format!("lg_{}_{}", o, f.name),
    }
}

/// Sufijo de nombre para los `impl From[X] for Y` (evita choques entre varios).
pub(super) fn from_suffix(i: &ImplDecl) -> Option<String> {
    if i.for_type.is_some() && i.target.name == "From" {
        i.target.args.first().map(|a| a.name.clone())
    } else {
        None
    }
}
