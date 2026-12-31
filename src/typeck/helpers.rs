use super::*;

pub(super) fn type_ref_contains_view(ty: &TypeRef) -> bool {
    ty.name == "str" || ty.name == "Slice" || ty.args.iter().any(type_ref_contains_view)
}

// ---------- utilidades de tipos ----------

pub(super) fn con(n: &str, args: Vec<Type>) -> Type {
    Type::Con(n.to_string(), args)
}

pub(super) fn con0(n: &str) -> Type {
    Type::Con(n.to_string(), Vec::new())
}

pub(super) fn unit() -> Type {
    con0("Unit")
}

pub(super) fn is_upper(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_uppercase())
}

pub(super) fn derives_copy(attrs: &[Attr]) -> bool {
    attrs
        .iter()
        .any(|a| a.name == "derive" && a.args.iter().any(|x| x == "Copy"))
}

pub(super) fn is_std_trait(s: &str) -> bool {
    STD_TRAITS.contains(&s)
}

pub(super) fn names_of(gs: &[GenericParam]) -> Vec<String> {
    gs.iter().map(|g| g.name.clone()).collect()
}

/// Reemplaza genéricos rígidos (`Con("T", [])`) por los tipos del mapa.
pub(super) fn subst_names(t: &Type, map: &HashMap<String, Type>) -> Type {
    match t {
        Type::Con(n, args) => {
            if args.is_empty() {
                if let Some(r) = map.get(n) {
                    return r.clone();
                }
            }
            Type::Con(
                n.clone(),
                args.iter().map(|a| subst_names(a, map)).collect(),
            )
        }
        Type::Fn(ps, r) => Type::Fn(
            ps.iter().map(|p| subst_names(p, map)).collect(),
            Box::new(subst_names(r, map)),
        ),
        other => other.clone(),
    }
}

/// Funciones tipadas de los módulos de la librería estándar de confianza.
/// Un módulo importado que no esté aquí sigue siendo opaco (`dyn`).
pub(super) fn std_module_fn(module: &str, name: &str) -> Option<(Vec<Type>, Type)> {
    match (module, name) {
        ("fs", "read_to_string") => Some((
            vec![con0("String")],
            con("Result", vec![con0("String"), con0("Error")]),
        )),
        ("fs", "write") => Some((
            vec![con0("String"), con0("String")],
            con("Result", vec![unit(), con0("Error")]),
        )),
        ("fs", "exists") => Some((vec![con0("String")], con0("Bool"))),
        ("net", "listen") => Some((
            vec![con0("String"), con0("Int")],
            con("Result", vec![con0("Listener"), con0("Error")]),
        )),
        _ => None,
    }
}

pub(super) fn builtin_fn_type(name: &str) -> Option<Type> {
    match name {
        "print" => Some(Type::Fn(vec![Type::Dyn], Box::new(unit()))),
        "env" => Some(Type::Fn(vec![con0("String")], Box::new(con0("String")))),
        "to_string" => Some(Type::Fn(vec![Type::Dyn], Box::new(con0("String")))),
        "error" => Some(Type::Fn(vec![con0("String")], Box::new(con0("Error")))),
        _ => None,
    }
}

/// Métodos conocidos de los tipos de la librería estándar. Los que no están
/// aquí se tratan como `dyn` (sin error) hasta tener la stdlib tipada.
pub(super) fn builtin_method(n: &str, targs: &[Type], name: &str) -> Option<(Vec<Type>, Type)> {
    let t0 = targs.first().cloned().unwrap_or(Type::Dyn);
    let t1 = targs.get(1).cloned().unwrap_or(Type::Dyn);
    let selfty = Type::Con(n.to_string(), targs.to_vec());
    match (n, name) {
        ("Int", "wrapping_add" | "wrapping_sub" | "wrapping_mul") => {
            Some((vec![con0("Int")], con0("Int")))
        }
        ("Int", "wrapping_neg") => Some((vec![], con0("Int"))),
        ("List", "len") => Some((vec![], con0("Int"))),
        ("List", "is_empty") => Some((vec![], con0("Bool"))),
        ("List", "push") => Some((vec![t0], unit())),
        ("List", "pop") => Some((vec![], con("Option", vec![t0]))),
        ("List", "get") => Some((vec![con0("Int")], con("Option", vec![t0]))),
        ("List", "contains") => Some((vec![t0], con0("Bool"))),
        ("List", "clear") => Some((vec![], unit())),
        ("Map", "len") => Some((vec![], con0("Int"))),
        ("Map", "get") => Some((vec![t0], con("Option", vec![t1]))),
        ("Map", "insert") => Some((vec![t0, t1], unit())),
        ("Map", "contains_key") => Some((vec![t0], con0("Bool"))),
        ("Map", "remove") => Some((vec![t0], con("Option", vec![t1]))),
        ("Map", "keys") => Some((vec![], con("List", vec![t0]))),
        ("Map", "values") => Some((vec![], con("List", vec![t1]))),
        ("Map", "is_empty") => Some((vec![], con0("Bool"))),
        ("Map", "clear") => Some((vec![], unit())),
        ("String", "len") | ("str", "len") => Some((vec![], con0("Int"))),
        ("String", "is_empty") | ("str", "is_empty") => Some((vec![], con0("Bool"))),
        ("String", "to_int") | ("str", "to_int") => {
            Some((vec![], con("Result", vec![con0("Int"), con0("Error")])))
        }
        ("Option", "is_some") | ("Option", "is_none") => Some((vec![], con0("Bool"))),
        ("Option", "unwrap") => Some((vec![], t0)),
        ("Result", "is_ok") | ("Result", "is_err") => Some((vec![], con0("Bool"))),
        ("Result", "unwrap") => Some((vec![], t0)),
        ("Listener", "accept") => Some((vec![], con("Result", vec![con0("Conn"), con0("Error")]))),
        ("Conn", "read_request") => {
            Some((vec![], con("Result", vec![con0("Request"), con0("Error")])))
        }
        ("Conn", "respond") => Some((
            vec![con0("Int"), con0("String")],
            con("Result", vec![unit(), con0("Error")]),
        )),
        ("Conn", "respond_with") => Some((
            vec![con0("Int"), con0("String"), con0("String")],
            con("Result", vec![unit(), con0("Error")]),
        )),
        ("Request", "header") => Some((vec![con0("String")], con("Option", vec![con0("String")]))),
        (_, "clone") => Some((vec![], selfty)),
        _ => None,
    }
}
