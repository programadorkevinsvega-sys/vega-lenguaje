use super::liveness_support::{expr_uses, pattern_bound_names};
/// Calcula live-in y registra live-out por línea. Las ramas unen sus
/// necesidades; los bucles resuelven su ecuación hasta estabilizarse.
pub(super) fn compute_live_after(
    stmts: &[Stmt],
    live_out: &HashSet<String>,
    after: &mut HashMap<usize, HashSet<String>>,
) -> HashSet<String> {
    let mut live = live_out.clone();
    for stmt in stmts.iter().rev() {
        after.insert(stmt.line, live.clone());
        live = match &stmt.kind {
            StmtKind::Let { name, value, .. } => {
                let mut uses = HashSet::new();
                expr_uses(value, &mut uses);
                live.remove(name);
                live.extend(uses);
                live
            }
            StmtKind::Assign { target, value } => {
                let mut uses = HashSet::new();
                expr_uses(value, &mut uses);
                if let Expr::Name(name) = target {
                    live.remove(name);
                } else {
                    expr_uses(target, &mut uses);
                }
                live.extend(uses);
                live
            }
            StmtKind::Return(value) => {
                let mut uses = HashSet::new();
                if let Some(value) = value {
                    expr_uses(value, &mut uses);
                }
                uses
            }
            StmtKind::Expr(expr) => {
                let mut uses = HashSet::new();
                expr_uses(expr, &mut uses);
                live.extend(uses);
                live
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut incoming = live.clone();
                if let Some(body) = else_body {
                    incoming.extend(compute_live_after(body, &live, after));
                }
                for (condition, body) in branches {
                    incoming.extend(compute_live_after(body, &live, after));
                    expr_uses(condition, &mut incoming);
                }
                incoming
            }
            StmtKind::While { cond, body } => {
                let mut head = live.clone();
                loop {
                    let body_in = compute_live_after(body, &head, after);
                    let mut next = live.clone();
                    next.extend(body_in);
                    expr_uses(cond, &mut next);
                    if next == head {
                        break;
                    }
                    head = next;
                }
                head
            }
            StmtKind::For {
                pattern,
                iter,
                body,
                ..
            } => {
                let bound = pattern_bound_names(pattern);
                let mut head = live.clone();
                loop {
                    let mut body_out = head.clone();
                    for name in &bound {
                        body_out.remove(name);
                    }
                    let mut body_in = compute_live_after(body, &body_out, after);
                    for name in &bound {
                        body_in.remove(name);
                    }
                    let mut next = live.clone();
                    next.extend(body_in);
                    expr_uses(iter, &mut next);
                    if next == head {
                        break;
                    }
                    head = next;
                }
                head
            }
            StmtKind::Match { scrutinee, arms } => {
                let mut incoming = live.clone();
                expr_uses(scrutinee, &mut incoming);
                for arm in arms {
                    let bound = pattern_bound_names(&arm.pattern);
                    let mut arm_out = live.clone();
                    for name in &bound {
                        arm_out.remove(name);
                    }
                    let mut arm_in = compute_live_after(&arm.body, &arm_out, after);
                    for name in &bound {
                        arm_in.remove(name);
                    }
                    incoming.extend(arm_in);
                }
                incoming
            }
            StmtKind::Break | StmtKind::Continue => live,
        };
    }
    live
}
use crate::ast::{Expr, Stmt, StmtKind};
use std::collections::{HashMap, HashSet};
