pub(super) fn merge(base: &Env, envs: &[Env]) -> Env {
    let mut out = base.clone();
    if envs.is_empty() {
        return out;
    }
    out.loans.clear();
    out.callables.clear();
    if let Some(first) = envs.first() {
        for (name, sig) in &first.callables {
            if envs.iter().all(|e| e.callables.get(name) == Some(sig)) {
                out.callables.insert(name.clone(), sig.clone());
            }
        }
    }
    for e in envs {
        for loan in &e.loans {
            if !out.loans.contains(loan) {
                out.loans.push(loan.clone());
            }
        }
    }
    out.places.clear();
    let mut place_keys = HashSet::new();
    for env in envs {
        place_keys.extend(env.places.keys().cloned());
    }
    for place in place_keys {
        let states: Vec<State> = envs
            .iter()
            .map(|env| env.places.get(&place).copied().unwrap_or(State::Live))
            .collect();
        let state = if states.iter().all(|state| *state == State::Moved) {
            State::Moved
        } else if states.iter().all(|state| *state == State::Live) {
            State::Live
        } else {
            State::MaybeMoved
        };
        if state != State::Live {
            out.places.insert(place, state);
        }
    }
    for (name, var) in out.vars.iter_mut() {
        let mut live = false;
        let mut moved = false;
        for e in envs {
            match e.vars.get(name).map(|v| v.state) {
                Some(State::Moved) => moved = true,
                Some(State::MaybeMoved) => {
                    live = true;
                    moved = true;
                }
                _ => live = true,
            }
        }
        var.state = match (live, moved) {
            (true, false) => State::Live,
            (false, true) => State::Moved,
            _ => State::MaybeMoved,
        };
    }
    out
}

pub(super) fn is_upper(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_uppercase())
}

pub(super) fn derives_copy(attrs: &[Attr]) -> bool {
    attrs
        .iter()
        .any(|a| a.name == "derive" && a.args.iter().any(|x| x == "Copy"))
}

/// Variable raíz de un lugar: `a`, `a.b`, `a[i].c` → "a".
pub(super) fn root_name(e: &Expr) -> Option<String> {
    match e {
        Expr::Name(n) => Some(n.clone()),
        Expr::Field { obj, .. } => root_name(obj),
        Expr::Index { obj, .. } => root_name(obj),
        _ => None,
    }
}

/// Descompone un lugar en raíz y proyecciones. Los índices se consideran
/// potencialmente aliasados hasta disponer de una prueba de disjunción.
pub(super) fn format_place(place: &PlacePath) -> String {
    let mut value = place.root.clone();
    for projection in &place.projections {
        match projection {
            Projection::Field(field) => value.push_str(&format!(".{}", field)),
            Projection::IndexUnknown => value.push_str("[_]"),
        }
    }
    value
}

pub(super) fn place_path(e: &Expr) -> Option<PlacePath> {
    match e {
        Expr::Name(n) => Some(PlacePath {
            root: n.clone(),
            projections: Vec::new(),
        }),
        Expr::Field { obj, name } => {
            let mut place = place_path(obj)?;
            place.projections.push(Projection::Field(name.clone()));
            Some(place)
        }
        Expr::Index { obj, .. } => {
            let mut place = place_path(obj)?;
            place.projections.push(Projection::IndexUnknown);
            Some(place)
        }
        _ => None,
    }
}

/// Nombres que introduce un patrón (los nombres con mayúscula inicial se
/// consideran variantes sin datos, no variables).
pub(super) fn pattern_names(p: &Pattern, out: &mut Vec<String>) {
    match p {
        Pattern::Bind(n) => {
            if !is_upper(n) {
                out.push(n.clone());
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                pattern_names(a, out);
            }
        }
        _ => {}
    }
}
use super::{Env, PlacePath, Projection, State};
use crate::ast::{Attr, Expr, Pattern};
use std::collections::HashSet;

pub(in crate::checker) fn places_overlap(a: &PlacePath, b: &PlacePath) -> bool {
    if a.root != b.root {
        return false;
    }
    a.projections
        .iter()
        .zip(&b.projections)
        .all(|(left, right)| left == right)
}
