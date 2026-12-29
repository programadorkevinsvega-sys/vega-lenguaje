use crate::ast::*;

use super::{rust_ident, rust_type, Generator};

impl<'a> Generator<'a> {
    pub(super) fn gen_block(&mut self, statements: &[Stmt], scoped: bool) -> Result<(), String> {
        if scoped {
            self.push_scope();
        }
        for statement in statements {
            self.gen_stmt(statement)?;
        }
        if scoped {
            self.pop_scope();
        }
        Ok(())
    }

    fn gen_stmt(&mut self, statement: &Stmt) -> Result<(), String> {
        match &statement.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                value,
            } => {
                let inferred = ty
                    .clone()
                    .or_else(|| self.expr_type(value))
                    .ok_or_else(|| format!("no se pudo determinar el tipo Rust de {}", name))?;
                let rendered_type = rust_type(&inferred, &self.opaque_type_names())?;
                let expression = self.gen_expr(value)?;
                self.line(&format!(
                    "let {}{}: {} = {};",
                    if *mutable { "mut " } else { "" },
                    rust_ident(name),
                    rendered_type,
                    expression
                ));
                self.bind(name, inferred);
            }
            StmtKind::Assign {
                target: Expr::Name(name),
                value,
            } => {
                let expression = self.gen_expr(value)?;
                if self.lookup(name).is_some() {
                    self.line(&format!("{} = {};", rust_ident(name), expression));
                } else {
                    let inferred = self.expr_type(value).ok_or_else(|| {
                        format!("no se pudo inferir el tipo de la nueva variable {}", name)
                    })?;
                    let rendered_type = rust_type(&inferred, &self.opaque_type_names())?;
                    self.line(&format!(
                        "let {}: {} = {};",
                        rust_ident(name),
                        rendered_type,
                        expression
                    ));
                    self.bind(name, inferred);
                }
            }
            StmtKind::Assign { .. } => {
                return Err(
                    "el backend Rust inicial solo admite asignación a variables locales"
                        .to_string(),
                );
            }
            StmtKind::Return(Some(value)) => {
                let expression = self.gen_expr(value)?;
                self.line(&format!("return {};", expression));
            }
            StmtKind::Return(None) => self.line("return;"),
            StmtKind::Expr(expression) => {
                let expression = self.gen_expr(expression)?;
                self.line(&format!("{};", expression));
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (index, (condition, body)) in branches.iter().enumerate() {
                    let condition = self.gen_expr(condition)?;
                    if index == 0 {
                        self.line(&format!("if {} {{", condition));
                    } else {
                        self.line(&format!("else if {} {{", condition));
                    }
                    self.indent += 1;
                    self.gen_block(body, true)?;
                    self.indent -= 1;
                    self.line("}");
                }
                if let Some(body) = else_body {
                    self.line("else {");
                    self.indent += 1;
                    self.gen_block(body, true)?;
                    self.indent -= 1;
                    self.line("}");
                }
            }
            StmtKind::While { cond, body } => {
                let condition = self.gen_expr(cond)?;
                self.line(&format!("while {} {{", condition));
                self.indent += 1;
                self.gen_block(body, true)?;
                self.indent -= 1;
                self.line("}");
            }
            StmtKind::Break => self.line("break;"),
            StmtKind::Continue => self.line("continue;"),
            StmtKind::For { .. } => {
                return Err("el backend Rust inicial todavía no soporta for".to_string())
            }
            StmtKind::Match { .. } => {
                return Err("el backend Rust inicial todavía no soporta match".to_string())
            }
        }
        Ok(())
    }
}
