use super::analysis_helpers::place_path;
use super::{Callee, Checker, Env, PlacePath, Projection, Ty};
use crate::ast::{BinOp, Expr, Literal};

impl Checker {
    pub(super) fn head_of_expr(&self, expr: &Expr, env: &Env) -> Option<String> {
        match expr {
            Expr::Name(name) => self.head_of_var(name),
            Expr::Lit(Literal::Str(_)) => Some("String".to_string()),
            Expr::Call { callee, .. } => match self.resolve(callee, env) {
                Callee::Func(sig) | Callee::Method(sig) => sig.ret_head,
                Callee::Ctor(name) => Some(name),
                Callee::Unknown => None,
            },
            _ => None,
        }
    }

    pub(super) fn view_sources(&self, expr: &Expr, env: &Env) -> Vec<PlacePath> {
        match expr {
            Expr::Call { callee, args } => {
                let sig = match self.resolve(callee, env) {
                    Callee::Func(sig) | Callee::Method(sig) => sig,
                    _ => return Vec::new(),
                };
                if sig.from_self {
                    if let Expr::Field { obj, .. } = &**callee {
                        place_path(obj).into_iter().collect()
                    } else {
                        Vec::new()
                    }
                } else {
                    sig.from
                        .and_then(|index| args.get(index))
                        .and_then(|arg| place_path(&arg.value))
                        .into_iter()
                        .collect()
                }
            }
            Expr::Name(name) => env
                .loans
                .iter()
                .filter(|loan| loan.holder.as_deref() == Some(name.as_str()))
                .map(|loan| loan.place.clone())
                .collect(),
            Expr::Field { .. } | Expr::Index { .. } => place_path(expr).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn infer_place_ty(&self, expr: &Expr, _env: &Env) -> Ty {
        let path = match place_path(expr) {
            Some(path) => path,
            None => return Ty::Unknown,
        };
        let mut head = match self
            .facts
            .heads
            .get(&(self.cur_fn.clone(), path.root.clone()))
        {
            Some(head) if head != "?" => head.clone(),
            _ => return Ty::Unknown,
        };
        let mut result = Ty::Unknown;
        for projection in &path.projections {
            match projection {
                Projection::Field(name) => {
                    let field_ty = match self.field_types.get(&(head.clone(), name.clone())) {
                        Some(field_ty) => field_ty,
                        None => return Ty::Unknown,
                    };
                    result = self.ty_of(field_ty);
                    head = field_ty.name.clone();
                }
                Projection::IndexUnknown => return Ty::Unknown,
            }
        }
        result
    }

    pub(super) fn infer(&self, e: &Expr, env: &Env) -> Ty {
        match e {
            Expr::Lit(_) => Ty::Copy,
            Expr::Unary { .. } => Ty::Copy,
            Expr::Binary { op, .. } => match op {
                BinOp::Add => Ty::Unknown, // podría ser concatenación de strings
                _ => Ty::Copy,
            },
            Expr::Name(n) => env.vars.get(n).map(|v| v.ty).unwrap_or(Ty::Unknown),
            Expr::List(_) | Expr::Map(_) => Ty::Owned,
            Expr::Field { .. } => self.infer_place_ty(e, env),
            Expr::Call { callee, .. } => match self.resolve(callee, env) {
                Callee::Func(sig) | Callee::Method(sig) => sig.ret,
                Callee::Ctor(n) => {
                    if self.copy_types.contains(&n) {
                        Ty::Copy
                    } else {
                        Ty::Owned
                    }
                }
                Callee::Unknown => Ty::Unknown,
            },
            _ => Ty::Unknown,
        }
    }
}
