use std::collections::HashMap;

use crate::ast::{Expr, Stmt, StmtKind};

pub(super) fn register_statement_expr_pairs(
    original: &[Stmt],
    lowered: &[Stmt],
    origins: &mut HashMap<usize, usize>,
) {
    for (original, lowered) in original.iter().zip(lowered) {
        match (&original.kind, &lowered.kind) {
            (StmtKind::Let { value: a, .. }, StmtKind::Let { value: b, .. }) => {
                register_expr_pair(a, b, origins);
            }
            (
                StmtKind::Assign {
                    target: at,
                    value: av,
                },
                StmtKind::Assign {
                    target: bt,
                    value: bv,
                },
            ) => {
                register_expr_pair(at, bt, origins);
                register_expr_pair(av, bv, origins);
            }
            (StmtKind::Return(Some(a)), StmtKind::Return(Some(b)))
            | (StmtKind::Expr(a), StmtKind::Expr(b)) => register_expr_pair(a, b, origins),
            (
                StmtKind::If {
                    branches: ab,
                    else_body: ae,
                },
                StmtKind::If {
                    branches: bb,
                    else_body: be,
                },
            ) => {
                for ((ac, abody), (bc, bbody)) in ab.iter().zip(bb) {
                    register_expr_pair(ac, bc, origins);
                    register_statement_expr_pairs(abody, bbody, origins);
                }
                if let (Some(a), Some(b)) = (ae, be) {
                    register_statement_expr_pairs(a, b, origins);
                }
            }
            (StmtKind::While { cond: ac, body: ab }, StmtKind::While { cond: bc, body: bb }) => {
                register_expr_pair(ac, bc, origins);
                register_statement_expr_pairs(ab, bb, origins);
            }
            (
                StmtKind::For {
                    iter: ai, body: ab, ..
                },
                StmtKind::For {
                    iter: bi, body: bb, ..
                },
            ) => {
                register_expr_pair(ai, bi, origins);
                register_statement_expr_pairs(ab, bb, origins);
            }
            (
                StmtKind::Match {
                    scrutinee: ae,
                    arms: aa,
                },
                StmtKind::Match {
                    scrutinee: be,
                    arms: ba,
                },
            ) => {
                register_expr_pair(ae, be, origins);
                for (a, b) in aa.iter().zip(ba) {
                    register_statement_expr_pairs(&a.body, &b.body, origins);
                }
            }
            (StmtKind::Return(None), StmtKind::Return(None))
            | (StmtKind::Break, StmtKind::Break)
            | (StmtKind::Continue, StmtKind::Continue) => {}
            _ => {}
        }
    }
}

pub(super) fn register_expr_pair(
    original: &Expr,
    lowered: &Expr,
    origins: &mut HashMap<usize, usize>,
) {
    origins.insert(
        lowered as *const Expr as usize,
        original as *const Expr as usize,
    );
    match (original, lowered) {
        (Expr::Unary { expr: a, .. }, Expr::Unary { expr: b, .. })
        | (Expr::Try(a), Expr::Try(b))
        | (Expr::Await(a), Expr::Await(b)) => register_expr_pair(a, b, origins),
        (
            Expr::Binary {
                lhs: al, rhs: ar, ..
            },
            Expr::Binary {
                lhs: bl, rhs: br, ..
            },
        ) => {
            register_expr_pair(al, bl, origins);
            register_expr_pair(ar, br, origins);
        }
        (
            Expr::Call {
                callee: ac,
                args: aa,
            },
            Expr::Call {
                callee: bc,
                args: ba,
            },
        ) => {
            register_expr_pair(ac, bc, origins);
            for (a, b) in aa.iter().zip(ba) {
                register_expr_pair(&a.value, &b.value, origins);
            }
        }
        (Expr::Field { obj: a, .. }, Expr::Field { obj: b, .. }) => {
            register_expr_pair(a, b, origins);
        }
        (Expr::Index { obj: ao, index: ai }, Expr::Index { obj: bo, index: bi }) => {
            register_expr_pair(ao, bo, origins);
            register_expr_pair(ai, bi, origins);
        }
        (Expr::Lambda { body: a, .. }, Expr::Lambda { body: b, .. }) => {
            register_expr_pair(a, b, origins);
        }
        (Expr::List(a), Expr::List(b)) => {
            for (a, b) in a.iter().zip(b) {
                register_expr_pair(a, b, origins);
            }
        }
        (Expr::Map(a), Expr::Map(b)) => {
            for ((ak, av), (bk, bv)) in a.iter().zip(b) {
                register_expr_pair(ak, bk, origins);
                register_expr_pair(av, bv, origins);
            }
        }
        (Expr::Lit(_) | Expr::Name(_), Expr::Lit(_) | Expr::Name(_)) => {}
        _ => {}
    }
}
