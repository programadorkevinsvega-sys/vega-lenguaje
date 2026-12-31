use super::model::{FnSig, Ty};
use crate::ast::Mode;

pub(crate) const COPY_BUILTINS: [&str; 15] = [
    "Int", "Int8", "Int16", "Int32", "Int64", "UInt", "UInt8", "UInt16", "UInt32", "UInt64",
    "Float", "Float32", "Float64", "Bool", "Char",
];

pub(in crate::checker) fn builtin_fn_sig(name: &str) -> Option<FnSig> {
    let (params, ret) = match name {
        "print" => (vec![Mode::Read], Ty::Copy),
        "env" => (vec![Mode::Read], Ty::Owned),
        "to_string" => (vec![Mode::Read], Ty::Owned),
        "error" => (vec![Mode::Read], Ty::Owned),
        "unit" => (vec![], Ty::Copy),
        _ => return None,
    };
    Some(FnSig {
        params,
        self_mode: None,
        ret,
        ret_head: match name {
            "env" | "to_string" => Some("String".to_string()),
            "error" => Some("Error".to_string()),
            "unit" | "print" => Some("Unit".to_string()),
            _ => None,
        },
        from: None,
        from_self: false,
    })
}

pub(in crate::checker) fn builtin_method_sig(head: &str, name: &str) -> Option<FnSig> {
    let (self_mode, params, ret) = match (head, name) {
        ("Int", "wrapping_add" | "wrapping_sub" | "wrapping_mul") => {
            (Mode::Read, vec![Mode::Read], Ty::Copy)
        }
        ("Int", "wrapping_neg") => (Mode::Read, vec![], Ty::Copy),
        ("List", "push") => (Mode::Mut, vec![Mode::Own], Ty::Copy),
        ("List", "contains") => (Mode::Read, vec![Mode::Read], Ty::Copy),
        ("List", "get") => (Mode::Read, vec![Mode::Read], Ty::Owned),
        ("List", "len") | ("List", "is_empty") => (Mode::Read, vec![], Ty::Copy),
        ("List", "pop") => (Mode::Mut, vec![], Ty::Owned),
        ("List", "clear") => (Mode::Mut, vec![], Ty::Copy),
        ("List", "clone") => (Mode::Read, vec![], Ty::Owned),
        ("Map", "insert") => (Mode::Mut, vec![Mode::Own, Mode::Own], Ty::Copy),
        ("Map", "get") | ("Map", "contains_key") => (Mode::Read, vec![Mode::Read], Ty::Unknown),
        ("Map", "remove") => (Mode::Mut, vec![Mode::Read], Ty::Owned),
        ("Map", "keys") | ("Map", "values") | ("Map", "clone") => (Mode::Read, vec![], Ty::Owned),
        ("Map", "len") | ("Map", "is_empty") => (Mode::Read, vec![], Ty::Copy),
        ("Map", "clear") => (Mode::Mut, vec![], Ty::Copy),
        ("String", "push") | ("String", "push_str") => (Mode::Mut, vec![Mode::Read], Ty::Copy),
        ("String", "clear") => (Mode::Mut, vec![], Ty::Copy),
        ("String", "insert") => (Mode::Mut, vec![Mode::Read, Mode::Read], Ty::Copy),
        ("String", "truncate") => (Mode::Mut, vec![Mode::Read], Ty::Copy),
        ("String", "len") | ("String", "is_empty") | ("str", "len") | ("str", "is_empty") => {
            (Mode::Read, vec![], Ty::Copy)
        }
        ("String", "to_int") | ("str", "to_int") => (Mode::Read, vec![], Ty::Owned),
        ("String", "clone") => (Mode::Read, vec![], Ty::Owned),
        ("Option", "is_some") | ("Option", "is_none") => (Mode::Read, vec![], Ty::Copy),
        ("Option", "unwrap") => (Mode::Own, vec![], Ty::Owned),
        ("Result", "is_ok") | ("Result", "is_err") => (Mode::Read, vec![], Ty::Copy),
        ("Result", "unwrap") => (Mode::Own, vec![], Ty::Owned),
        _ => return None,
    };
    Some(FnSig {
        params,
        self_mode: Some(self_mode),
        ret,
        ret_head: builtin_method_ret_head(head, name),
        from: None,
        from_self: false,
    })
}

fn builtin_method_ret_head(head: &str, name: &str) -> Option<String> {
    let result = match (head, name) {
        ("Int", "wrapping_add" | "wrapping_sub" | "wrapping_mul" | "wrapping_neg") => "Int",
        ("List", "push" | "clear")
        | ("Map", "insert" | "clear")
        | ("String", "push" | "push_str" | "clear" | "insert" | "truncate") => "Unit",
        ("List", "contains" | "is_empty")
        | ("Map", "contains_key" | "is_empty")
        | ("String", "is_empty")
        | ("Option", "is_some" | "is_none")
        | ("Result", "is_ok" | "is_err") => "Bool",
        ("List", "len") | ("Map", "len") | ("String", "len") => "Int",
        ("List", "get" | "pop") | ("Map", "get" | "remove") => "Option",
        ("Map", "keys") | ("Map", "values") => "List",
        ("Map", "clone") => "Map",
        ("String", "to_int") | ("str", "to_int") => "Result",
        ("String", "clone") => "String",
        ("Option", "unwrap") | ("Result", "unwrap") => return None,
        _ => return None,
    };
    Some(result.to_string())
}
