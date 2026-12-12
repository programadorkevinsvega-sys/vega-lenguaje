//! Backend Rust nativo para programas Vega que importan bibliotecas Rust.
//!
//! Las llamadas se emiten como llamadas Rust normales a dependencias Cargo.
//! No se generan thunks C ni se convierten handles en punteros. rustc verifica
//! firmas, movimientos, préstamos y destrucción mediante Drop.
//!
//! Subconjunto inicial: main, escalares, handles externos opacos, llamadas
//! externas libres y métodos, variables, asignación, if y while. Lo demás se
//! rechaza explícitamente hasta que tenga una traducción verificada.

use std::collections::HashMap;

use crate::ast::*;

struct Generator<'a> {
    externs: Vec<&'a ExternDecl>,
    scopes: Vec<HashMap<String, TypeRef>>,
    output: String,
    indent: usize,
    main_returns_result: bool,
}

pub fn generate(program: &Program) -> Result<String, String> {
    let mut externs = Vec::new();
    let mut main = None;

    for item in &program.items {
        match item {
            Item::Import(_) => {}
            Item::Extern(external) => {
                if external.abi != ExternAbi::Rust {
                    return Err(format!(
                        "el backend Rust nativo no puede tratar {} como Rust: el bloque declara ABI C",
                        external.module
                    ));
                }
                if external.module.split('.').any(|part| !is_rust_ident(part)) {
                    return Err(format!(
                        "la ruta del módulo Rust {} no es válida",
                        external.module
                    ));
                }
                for ty in &external.types {
                    if !ty.fields.is_empty() {
                        return Err(format!(
                            "el tipo externo Rust {}.{} debe ser opaco; no se importan campos ni layouts",
                            external.module, ty.name
                        ));
                    }
                }
                let opaque_types = external
                    .types
                    .iter()
                    .map(|ty| format!("{}.{}", external.module, ty.name))
                    .collect::<Vec<_>>();
                for external_type in &external.types {
                    if !is_rust_ident(&external_type.name) {
                        return Err(format!(
                            "el nombre de tipo Rust {}.{} no es un identificador válido",
                            external.module, external_type.name
                        ));
                    }
                }
                for function in &external.functions {
                    if function.is_async {
                        return Err(format!(
                            "la función Rust {}.{} es async; solo se admiten llamadas síncronas",
                            external.module, function.name
                        ));
                    }
                    if !function.generics.is_empty() {
                        return Err(format!(
                            "la función Rust {}.{} es genérica; falta especialización explícita",
                            external.module, function.name
                        ));
                    }
                    let return_type = function.ret.as_ref().ok_or_else(|| {
                        format!(
                            "la función Rust {}.{} debe declarar retorno",
                            external.module, function.name
                        )
                    })?;
                    if return_type.name == "str" {
                        let origin = function.from.as_deref().ok_or_else(|| {
                            format!(
                                "la función Rust {}.{} retorna str y debe declarar from",
                                external.module, function.name
                            )
                        })?;
                        let valid_origin = if origin == "self" {
                            function.params.first().is_some_and(|param| {
                                param.name == "self" && param.mode == Mode::Read
                            })
                        } else {
                            function.params.iter().any(|param| {
                                param.name == origin
                                    && param.mode == Mode::Read
                                    && param
                                        .ty
                                        .as_ref()
                                        .is_some_and(|ty| ty.name == "String" || ty.name == "str")
                            })
                        };
                        if !valid_origin {
                            return Err(format!(
                                "el origen from {} de {}.{} no es un préstamo read verificable",
                                origin, external.module, function.name
                            ));
                        }
                    } else if function.from.is_some() {
                        return Err(format!(
                            "{}::{} declara from pero no devuelve str",
                            external.module, function.name
                        ));
                    }
                    if !is_supported_abi_type(return_type, &opaque_types) {
                        return Err(format!(
                            "el retorno {} de {}.{} no pertenece al subconjunto Rust soportado (escalares, String, str, Result y handles opacos)",
                            return_type.name, external.module, function.name
                        ));
                    }
                    for param in &function.params {
                        let parameter_type = param.ty.as_ref().ok_or_else(|| {
                            format!(
                                "el parámetro Rust {}.{} debe tener tipo",
                                external.module, function.name
                            )
                        })?;
                        if !is_supported_abi_type(parameter_type, &opaque_types) {
                            return Err(format!(
                                "el parámetro {} de {}.{} usa el tipo {} fuera del subconjunto Rust soportado",
                                param.name, external.module, function.name, parameter_type.name
                            ));
                        }
                        if parameter_type.name == "str" && param.mode != Mode::Read {
                            return Err(format!(
                                "el parámetro str {}::{} solo admite read",
                                external.module, function.name
                            ));
                        }
                    }
                }
                externs.push(external);
            }
            Item::Fn(function) if function.name == "main" => {
                if main.is_some() {
                    return Err("hay más de una función main".to_string());
                }
                if !function.params.is_empty() || !function.generics.is_empty() {
                    return Err(
                        "main no admite parámetros ni genéricos en el backend Rust inicial"
                            .to_string(),
                    );
                }
                let result_main = function.ret.as_ref().is_some_and(|ret| {
                    ret.name == "Result"
                        && ret.args.len() == 2
                        && ret.args[0].name == "Unit"
                        && ret.args[0].args.is_empty()
                });
                let unit_main = function
                    .ret
                    .as_ref()
                    .is_none_or(|ret| ret.name == "Unit" && ret.args.is_empty());
                if !unit_main && !result_main {
                    return Err("main debe devolver Unit o Result[Unit, ErrorRust]".to_string());
                }
                main = Some(function);
            }
            Item::Fn(function) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera funciones Vega auxiliares: {}",
                    function.name
                ));
            }
            Item::Struct(structure) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera el struct Vega {}",
                    structure.name
                ));
            }
            Item::Enum(enumeration) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera el enum Vega {}",
                    enumeration.name
                ));
            }
            Item::Trait(trait_decl) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera el trait Vega {}",
                    trait_decl.name
                ));
            }
            Item::Impl(implementation) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera impl {}",
                    implementation.target.name
                ));
            }
        }
    }

    if externs.is_empty() {
        return Err("no hay un bloque extern Rust para seleccionar el backend nativo".to_string());
    }
    let main = main.ok_or_else(|| "no hay una función main".to_string())?;

    let all_opaque_types = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Extern(external) if external.abi == ExternAbi::Rust => Some(external),
            _ => None,
        })
        .flat_map(|external| {
            external
                .types
                .iter()
                .filter(|ty| ty.fields.is_empty())
                .map(move |ty| format!("{}.{}", external.module, ty.name))
        })
        .collect::<Vec<_>>();
    let main_returns_result = main.ret.as_ref().is_some_and(|ret| ret.name == "Result");
    let main_signature = if main_returns_result {
        format!(
            " -> {}",
            rust_type(main.ret.as_ref().expect("Result main"), &all_opaque_types)?
        )
    } else {
        String::new()
    };
    let mut generator = Generator {
        externs,
        scopes: vec![HashMap::new()],
        output: format!("// Generado por Vega: llamadas Rust nativas a las dependencias Cargo.\nfn main(){} {{\n", main_signature),
        indent: 1,
        main_returns_result,
    };
    let body = main
        .body
        .as_deref()
        .ok_or_else(|| "main no tiene cuerpo".to_string())?;
    generator.gen_block(body, false)?;
    generator.output.push_str("}\n");
    Ok(generator.output)
}

impl<'a> Generator<'a> {
    fn line(&mut self, value: &str) {
        for _ in 0..self.indent {
            self.output.push_str("    ");
        }
        self.output.push_str(value);
        self.output.push('\n');
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn bind(&mut self, name: &str, ty: TypeRef) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<TypeRef> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    fn opaque_type_names(&self) -> Vec<String> {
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

    fn external_function(&self, module: &str, name: &str) -> Option<&'a FnDecl> {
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

    fn external_method(&self, receiver: &TypeRef, name: &str) -> Option<&'a FnDecl> {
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

    fn expr_type(&self, expr: &Expr) -> Option<TypeRef> {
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

    fn gen_block(&mut self, statements: &[Stmt], scoped: bool) -> Result<(), String> {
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

    fn gen_expr(&self, expr: &Expr) -> Result<String, String> {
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

fn type_contains_view(ty: &TypeRef) -> bool {
    ty.name == "str" || ty.name == "Slice" || ty.args.iter().any(type_contains_view)
}

fn is_supported_abi_type(ty: &TypeRef, opaque_types: &[String]) -> bool {
    match ty.name.as_str() {
        "Result" => {
            ty.args.len() == 2
                && ty.args.iter().all(|argument| !type_contains_view(argument))
                && is_supported_abi_type(&ty.args[0], opaque_types)
                && is_supported_abi_type(&ty.args[1], opaque_types)
        }
        "String" | "str" => ty.args.is_empty(),
        "Int" | "Int32" | "Int64" | "UInt" | "UInt32" | "UInt64" | "Float" | "Float32"
        | "Float64" | "Bool" | "Unit" => ty.args.is_empty(),
        _ => ty.args.is_empty() && opaque_types.iter().any(|opaque| opaque == &ty.name),
    }
}

fn plain_type(name: &str) -> TypeRef {
    TypeRef {
        name: name.to_string(),
        args: Vec::new(),
    }
}

fn is_copy_type(ty: &TypeRef) -> bool {
    ty.args.is_empty()
        && matches!(
            ty.name.as_str(),
            "Int"
                | "Int8"
                | "Int16"
                | "Int32"
                | "Int64"
                | "UInt"
                | "UInt8"
                | "UInt16"
                | "UInt32"
                | "UInt64"
                | "Float"
                | "Float32"
                | "Float64"
                | "Bool"
                | "Char"
                | "Unit"
        )
}

fn rust_type(ty: &TypeRef, opaque_types: &[String]) -> Result<String, String> {
    if ty.name == "Result" {
        if ty.args.len() != 2 || !is_supported_abi_type(ty, opaque_types) {
            return Err("Result Rust requiere exactamente dos tipos admitidos".to_string());
        }
        return Ok(format!(
            "Result<{}, {}>",
            rust_type(&ty.args[0], opaque_types)?,
            rust_type(&ty.args[1], opaque_types)?
        ));
    }
    if !ty.args.is_empty() {
        return Err(format!(
            "el tipo genérico Rust {} no está soportado",
            ty.name
        ));
    }
    match ty.name.as_str() {
        "Int" | "Int64" => Ok("i64".to_string()),
        "Int32" => Ok("i32".to_string()),
        "UInt" | "UInt64" => Ok("u64".to_string()),
        "UInt32" => Ok("u32".to_string()),
        "Float" | "Float64" => Ok("f64".to_string()),
        "Float32" => Ok("f32".to_string()),
        "Bool" => Ok("bool".to_string()),
        "Char" => Ok("char".to_string()),
        "Unit" => Ok("()".to_string()),
        "String" => Ok("String".to_string()),
        "str" => Ok("&str".to_string()),
        name if opaque_types.iter().any(|opaque| opaque == name) => Ok(rust_path(name)),
        name if name.contains('.') => Err(format!(
            "el tipo externo {} no fue declarado como opaco en extern Rust",
            name
        )),
        name if is_rust_ident(name) => Ok(name.to_string()),
        _ => Err(format!(
            "no se puede representar {} en el backend Rust",
            ty.name
        )),
    }
}

fn rust_path(path: &str) -> String {
    path.split('.')
        .map(rust_ident)
        .collect::<Vec<_>>()
        .join("::")
}

fn is_rust_ident(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

fn rust_ident(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
        "return", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
        "while", "async", "await", "dyn",
    ];
    if KEYWORDS.contains(&name) {
        format!("r#{}", name)
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    fn generate_source(source: &str) -> Result<String, String> {
        let tokens = Lexer::new(source).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        generate(&program)
    }

    #[test]
    fn genera_llamadas_rust_nativas_y_mods_de_ownership() {
        let source = r#"
import rust_math

extern "Rust" rust_math:
    type Counter
    fn add(a: Int, b: Int) -> Int
    fn new_counter(value: Int) -> rust_math.Counter
    fn read_counter(counter: read rust_math.Counter) -> Int
    fn update_counter(counter: mut rust_math.Counter, amount: Int) -> Unit
    fn consume_counter(counter: own rust_math.Counter) -> Int

fn main():
    total = rust_math.add(40, 2)
    var counter = rust_math.new_counter(total)
    before = rust_math.read_counter(counter)
    rust_math.update_counter(mut counter, 3)
    after = rust_math.read_counter(counter)
    consumed = rust_math.consume_counter(counter)
    print(before + after + consumed)
"#;
        let generated = generate_source(source).expect("backend Rust");
        assert!(generated.contains("rust_math::add(40, 2)"), "{}", generated);
        assert!(
            generated.contains("rust_math::read_counter(&(counter))"),
            "{}",
            generated
        );
        assert!(
            generated.contains("rust_math::update_counter(&mut (counter), 3)"),
            "{}",
            generated
        );
        assert!(
            generated.contains("rust_math::consume_counter(counter)"),
            "{}",
            generated
        );
        assert!(!generated.contains("extern \"C\""), "{}", generated);
    }

    #[test]
    fn la_primera_asignacion_declara_un_binding_rust() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    fn add(left: Int, right: Int) -> Int
fn main():
    total = rust_math.add(40, 2)
    print(total)
"#;
        let generated = generate_source(source).expect("backend Rust");
        assert!(
            generated.contains("let total: i64 = rust_math::add(40, 2);"),
            "{}",
            generated
        );
    }

    #[test]
    fn genera_metodos_con_ufcs_y_receptor_prestado_o_movido() {
        let source = r#"
import rust_math

extern "Rust" rust_math:
    type Counter
    fn new_counter(value: Int) -> rust_math.Counter
    fn value(self: read rust_math.Counter) -> Int
    fn increment(self: mut rust_math.Counter, amount: Int) -> Unit
    fn into_value(self: own rust_math.Counter) -> Int

fn main():
    var counter = rust_math.new_counter(1)
    a = counter.value()
    counter.increment(2)
    b = counter.into_value()
    print(a + b)
"#;
        let generated = generate_source(source).expect("backend Rust");
        assert!(
            generated.contains("rust_math::Counter::value(&(counter))"),
            "{}",
            generated
        );
        assert!(
            generated.contains("rust_math::Counter::increment(&mut (counter), 2)"),
            "{}",
            generated
        );
        assert!(
            generated.contains("rust_math::Counter::into_value(counter)"),
            "{}",
            generated
        );
    }

    #[test]
    fn genera_strings_views_y_result_con_abi_rust_nativo() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
    fn consume(text: own String) -> Int
    fn checked(text: read String) -> Result[Int, rust_math.Failure]
fn main() -> Result[Unit, rust_math.Failure]:
    var text = "Vega"
    view = rust_math.prefix(text)
    print(view)
    rust_math.append(mut text)
    length = rust_math.consume(text)
    checked = rust_math.checked("Vega")?
    print(length + checked)
    return Ok(unit)
"#;
        let generated = generate_source(source).expect("backend Rust");
        assert!(
            generated.contains("fn main() -> Result<(), rust_math::Failure>"),
            "{}",
            generated
        );
        assert!(
            generated.contains("rust_math::prefix((text).as_str())"),
            "{}",
            generated
        );
        assert!(
            generated.contains("rust_math::append(&mut (text))"),
            "{}",
            generated
        );
        assert!(
            generated.contains("rust_math::consume(text)"),
            "{}",
            generated
        );
        assert!(
            generated.contains("(rust_math::checked((\"Vega\".to_string()).as_str()))?"),
            "{}",
            generated
        );
        assert!(generated.contains("Ok(())"), "{}", generated);
        assert!(!generated.contains("extern \"C\""), "{}", generated);
    }

    #[test]
    fn rechaza_vista_rust_sin_from_y_vistas_dentro_de_result() {
        let missing_from = r#"
import rust_math
extern "Rust" rust_math:
    fn bad(text: read String) -> str
fn main():
    return
"#;
        assert!(generate_source(missing_from)
            .unwrap_err()
            .contains("debe declarar from"));

        let nested_view = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    fn bad(text: read String) -> Result[str, rust_math.Failure]
fn main():
    return
"#;
        assert!(generate_source(nested_view)
            .unwrap_err()
            .contains("no pertenece al subconjunto"));
    }

    #[test]
    fn rechaza_funciones_externas_rust_async() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    async fn fetch_value() -> Int
fn main():
    return
"#;
        let error = generate_source(source).unwrap_err();
        assert!(error.contains("es async"), "{error}");
        assert!(
            error.contains("solo se admiten llamadas síncronas"),
            "{error}"
        );
    }

    #[test]
    fn rechaza_metodos_externos_rust_genericos() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    type Counter
    fn transform[T](self: read rust_math.Counter, value: T) -> T
fn main():
    return
"#;
        let error = generate_source(source).unwrap_err();
        assert!(error.contains("es genérica"), "{error}");
        assert!(error.contains("falta especialización explícita"), "{error}");
    }

    #[test]
    fn rechaza_explicitamente_programas_mixtos_c_y_rust() {
        let source = r#"
import rust_math
import c_math
extern "Rust" rust_math:
    fn add(left: Int, right: Int) -> Int
extern "C" c_math:
    fn subtract(left: Int, right: Int) -> Int
fn main():
    return
"#;
        let tokens = Lexer::new(source).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");

        let rust_error = generate(&program).unwrap_err();
        assert!(rust_error.contains("bloque declara ABI C"), "{rust_error}");

        let c_errors = crate::codegen::generate(&program).unwrap_err();
        assert!(
            c_errors.iter().any(|error| error.msg.contains("ABI Rust")
                && error.msg.contains("no puede emitirse como C")),
            "{c_errors:?}"
        );
    }

    #[test]
    fn rechaza_layouts_y_genericos_no_soportados() {
        let layout = r#"
import rust_math
extern "Rust" rust_math:
    type Counter:
        raw: Int
fn main():
    return
"#;
        assert!(generate_source(layout)
            .unwrap_err()
            .contains("debe ser opaco"));

        let generic = r#"
import rust_math
extern "Rust" rust_math:
    fn identity[T](value: T) -> T
fn main():
    return
"#;
        assert!(generate_source(generic).unwrap_err().contains("genérica"));
    }
}
