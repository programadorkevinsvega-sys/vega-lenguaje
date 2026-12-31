use super::analysis_helpers::pattern_names;

pub(super) fn expr_uses(expr: &Expr, out: &mut HashSet<String>) {
    match expr {
        Expr::Lit(_) => {}
        Expr::Name(name) => {
            out.insert(name.clone());
        }
        Expr::Unary { expr, .. } | Expr::Try(expr) | Expr::Await(expr) => expr_uses(expr, out),
        Expr::Binary { lhs, rhs, .. } => {
            expr_uses(lhs, out);
            expr_uses(rhs, out);
        }
        Expr::Call { callee, args } => {
            expr_uses(callee, out);
            for arg in args {
                expr_uses(&arg.value, out);
            }
        }
        Expr::Field { obj, .. } => expr_uses(obj, out),
        Expr::Index { obj, index } => {
            expr_uses(obj, out);
            expr_uses(index, out);
        }
        Expr::Lambda { params, body } => {
            let mut captured = HashSet::new();
            expr_uses(body, &mut captured);
            for param in params {
                captured.remove(param);
            }
            out.extend(captured);
        }
        Expr::List(items) => {
            for item in items {
                expr_uses(item, out);
            }
        }
        Expr::Map(items) => {
            for (key, value) in items {
                expr_uses(key, out);
                expr_uses(value, out);
            }
        }
    }
}

pub(super) fn pattern_bound_names(pattern: &Pattern) -> HashSet<String> {
    let mut names = Vec::new();
    pattern_names(pattern, &mut names);
    names.into_iter().collect()
}
use crate::ast::{Expr, Pattern};
use std::collections::HashSet;
