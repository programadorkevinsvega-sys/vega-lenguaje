use crate::ast::*;

use super::{is_copy_type, rust_ident, rust_path, Generator};

impl<'a> Generator<'a> {
    pub(super) fn gen_expr(&self, expr: &Expr) -> Result<String, String> {
        match expr {
            Expr::Lit(literal) => Ok(match literal {
                Literal::Int(value) => value.to_string(),
                Literal::Float(value) => format!("{:?}", value),
                Literal::Bool(value) => value.to_string(),
                Literal::Str(value) => format!("{:?}.to_string()", value),
            }),
            Expr::Name(name) if name == "unit" => Ok("()".to_string()),
            Expr::Name(name) => Ok(rust_ident(name)),
            Expr::Unary { op, expr } => {
                let value = self.gen_expr(expr)?;
                Ok(format!(
                    "({}{})",
                    match op {
                        UnOp::Neg => "-",
                        UnOp::Not => "!",
                    },
                    value
                ))
            }
            Expr::Binary { op, lhs, rhs } => {
                let left = self.gen_expr(lhs)?;
                let right = self.gen_expr(rhs)?;
                let operator = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Rem => "%",
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    BinOp::Ge => ">=",
                    BinOp::And => "&&",
                    BinOp::Or => "||",
                };
                Ok(format!("({} {} {})", left, operator, right))
            }
            Expr::Call { callee, args } => self.gen_call(callee, args),
            Expr::Try(inner) => {
                if !self.main_returns_result {
                    return Err("el operador ? requiere que main devuelva Result[Unit, E] en el backend Rust".to_string());
                }
                let ty = self.expr_type(inner).ok_or_else(|| {
                    "no se pudo determinar el tipo del valor al que se aplica ?".to_string()
                })?;
                if ty.name != "Result" || ty.args.len() != 2 {
                    return Err(
                        "el operador ? del backend Rust solo admite Result[T, E], no Option"
                            .to_string(),
                    );
                }
                Ok(format!("({})?", self.gen_expr(inner)?))
            }
            Expr::Field { .. } => {
                Err("no se permite acceder a campos de un handle Rust opaco".to_string())
            }
            Expr::Index { .. } => {
                Err("el backend Rust inicial todavía no soporta indexación".to_string())
            }
            Expr::Await(_) => {
                Err("el backend Rust inicial solo admite llamadas síncronas".to_string())
            }
            Expr::Lambda { .. } => {
                Err("el backend Rust inicial todavía no soporta closures Vega".to_string())
            }
            Expr::List(_) | Expr::Map(_) => {
                Err("el backend Rust inicial todavía no soporta colecciones Vega".to_string())
            }
        }
    }

    fn gen_call(&self, callee: &Expr, args: &[Arg]) -> Result<String, String> {
        match callee {
            Expr::Name(name) if name == "print" => {
                if args.len() != 1 {
                    return Err(
                        "print recibe exactamente un argumento en el backend Rust inicial"
                            .to_string(),
                    );
                }
                Ok(format!(
                    "println!(\"{{}}\", {})",
                    self.gen_expr(&args[0].value)?
                ))
            }
            Expr::Name(name) if name == "Ok" || name == "Err" => {
                if args.len() != 1 {
                    return Err(format!("{} recibe exactamente un argumento", name));
                }
                Ok(format!("{}({})", name, self.gen_expr(&args[0].value)?))
            }
            Expr::Field { obj, name } => {
                if let Expr::Name(module) = obj.as_ref() {
                    if let Some(function) = self.external_function(module, name) {
                        return self.gen_external_call(
                            function,
                            None,
                            args,
                            format!("{}::{}", rust_path(module), rust_ident(name)),
                        );
                    }
                }
                let receiver_type = self.expr_type(obj).ok_or_else(|| {
                    format!(
                        "no se pudo resolver el tipo del receptor para el método Rust {}",
                        name
                    )
                })?;
                let function = self.external_method(&receiver_type, name).ok_or_else(|| {
                    format!(
                        "no existe contrato extern Rust para el método {} del tipo {}",
                        name, receiver_type.name
                    )
                })?;
                self.gen_external_call(
                    function,
                    Some(obj.as_ref()),
                    args,
                    format!("{}::{}", rust_path(&receiver_type.name), rust_ident(name)),
                )
            }
            _ => Err(
                "el backend Rust inicial solo admite llamadas a funciones Rust contratadas"
                    .to_string(),
            ),
        }
    }

    fn gen_external_call(
        &self,
        function: &FnDecl,
        receiver: Option<&Expr>,
        args: &[Arg],
        path: String,
    ) -> Result<String, String> {
        let receiver_param = function.params.first().filter(|param| param.name == "self");
        let expected_args = function.params.len() - usize::from(receiver_param.is_some());
        if expected_args != args.len() {
            return Err(format!(
                "la función Rust {} espera {} argumentos y recibió {}",
                function.name,
                expected_args,
                args.len()
            ));
        }
        if receiver_param.is_some() != receiver.is_some() {
            return Err(format!(
                "el receptor de {} no coincide con su contrato Rust",
                function.name
            ));
        }
        let mut rendered = Vec::new();
        if let (Some(param), Some(receiver)) = (receiver_param, receiver) {
            rendered.push(self.gen_argument(receiver, param.mode, param.ty.as_ref())?);
        }
        for (parameter, argument) in function
            .params
            .iter()
            .filter(|param| param.name != "self")
            .zip(args)
        {
            rendered.push(self.gen_argument(
                &argument.value,
                parameter.mode,
                parameter.ty.as_ref(),
            )?);
        }
        Ok(format!("{}({})", path, rendered.join(", ")))
    }

    fn gen_argument(
        &self,
        expr: &Expr,
        mode: Mode,
        parameter_type: Option<&TypeRef>,
    ) -> Result<String, String> {
        let value = self.gen_expr(expr)?;
        let parameter_type =
            parameter_type.ok_or_else(|| "falta el tipo del parámetro Rust".to_string())?;
        let actual_type = self.expr_type(expr);
        if parameter_type.name == "String" || parameter_type.name == "str" {
            return match (parameter_type.name.as_str(), mode) {
                ("String", Mode::Read) | ("str", Mode::Read) => {
                    if actual_type.as_ref().is_some_and(|ty| ty.name == "str") {
                        Ok(value)
                    } else {
                        Ok(format!("({}).as_str()", value))
                    }
                }
                ("String", Mode::Mut) => Ok(format!("&mut ({})", value)),
                ("String", Mode::Own) => Ok(value),
                ("str", _) => Err("una vista str solo puede pasarse como read".to_string()),
                _ => unreachable!(),
            };
        }
        let is_copy = is_copy_type(parameter_type);
        Ok(match mode {
            Mode::Own => value,
            Mode::Mut => format!("&mut ({})", value),
            Mode::Read if is_copy => value,
            Mode::Read => format!("&({})", value),
        })
    }
}
