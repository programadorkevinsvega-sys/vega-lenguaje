use std::collections::HashMap;

use crate::ast::*;

use super::{plain_type, Generator};

impl<'a> Generator<'a> {
    pub(super) fn line(&mut self, value: &str) {
        for _ in 0..self.indent {
            self.output.push_str("    ");
        }
        self.output.push_str(value);
        self.output.push('\n');
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    pub(super) fn bind(&mut self, name: &str, ty: TypeRef) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    pub(super) fn lookup(&self, name: &str) -> Option<TypeRef> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    pub(super) fn opaque_type_names(&self) -> Vec<String> {
        self.externs
            .iter()
            .flat_map(|external| {
                external
                    .types
                    .iter()
                    .filter(|ty| ty.fields.is_empty())
                    .map(move |ty| format!("{}.{}", external.module, ty.name))
            })
            .collect()
    }

    pub(super) fn external_function(&self, module: &str, name: &str) -> Option<&'a FnDecl> {
        self.externs
            .iter()
            .find(|external| external.module == module)
            .and_then(|external| {
                external.functions.iter().find(|function| {
                    function.name == name
                        && !function.params.iter().any(|param| param.name == "self")
                })
            })
    }

    pub(super) fn external_method(&self, receiver: &TypeRef, name: &str) -> Option<&'a FnDecl> {
        self.externs
            .iter()
            .flat_map(|external| external.functions.iter())
            .find(|function| {
                function.name == name
                    && function.params.first().is_some_and(|param| {
                        param.name == "self"
                            && param.ty.as_ref().is_some_and(|ty| ty.name == receiver.name)
                    })
            })
    }

    pub(super) fn expr_type(&self, expr: &Expr) -> Option<TypeRef> {
        match expr {
            Expr::Lit(Literal::Int(_)) => Some(plain_type("Int")),
            Expr::Lit(Literal::Float(_)) => Some(plain_type("Float")),
            Expr::Lit(Literal::Bool(_)) => Some(plain_type("Bool")),
            Expr::Lit(Literal::Str(_)) => Some(plain_type("String")),
            Expr::Name(name) => self.lookup(name),
            Expr::Unary { expr, .. } => self.expr_type(expr),
            Expr::Binary { lhs, .. } => self.expr_type(lhs),
            Expr::Call { callee, .. } => match callee.as_ref() {
                Expr::Field { obj, name } => {
                    let module_function = if let Expr::Name(module) = obj.as_ref() {
                        self.external_function(module, name)
                            .and_then(|function| function.ret.clone())
                    } else {
                        None
                    };
                    module_function.or_else(|| {
                        self.expr_type(obj).and_then(|receiver| {
                            self.external_method(&receiver, name)
                                .and_then(|function| function.ret.clone())
                        })
                    })
                }
                Expr::Name(name) if name == "print" => Some(plain_type("Unit")),
                _ => None,
            },
            Expr::Try(inner) => self.expr_type(inner).and_then(|ty| {
                if ty.name == "Result" && ty.args.len() == 2 {
                    Some(ty.args[0].clone())
                } else {
                    None
                }
            }),
            Expr::Field { .. }
            | Expr::Index { .. }
            | Expr::Await(_)
            | Expr::Lambda { .. }
            | Expr::List(_)
            | Expr::Map(_) => None,
        }
    }
}
