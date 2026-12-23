//! Initial typed IR for the scalar native-assembly backend.
//! The common Vega type and ownership passes run before this lowering.
//! Unsupported values and operations are rejected, never reinterpreted.

use std::collections::HashMap;

use crate::ast::{
    BinOp, Expr, FnDecl, Item, Literal, Mode, Program, Stmt, StmtKind, TypeRef, UnOp,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarType {
    Int,
    Bool,
    Unit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub params: Vec<ScalarType>,
    pub return_type: ScalarType,
    /// 64-bit stack slots; parameters occupy the first slots.
    pub locals: Vec<ScalarType>,
    pub body: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Declare {
        slot: usize,
        value: Expression,
    },
    Assign {
        slot: usize,
        value: Expression,
    },
    Evaluate(Expression),
    Return(Option<Expression>),
    If {
        branches: Vec<(Expression, Vec<Statement>)>,
        else_body: Option<Vec<Statement>>,
    },
    While {
        condition: Expression,
        body: Vec<Statement>,
    },
    Break,
    Continue,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expression {
    pub ty: ScalarType,
    pub kind: ExpressionKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionKind {
    Int(i64),
    Bool(bool),
    Local(usize),
    Unary {
        op: UnOp,
        value: Box<Expression>,
    },
    Binary {
        op: BinOp,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Call {
        name: String,
        args: Vec<Expression>,
    },
    Print(Box<Expression>),
}

#[derive(Clone, Debug)]
struct Signature {
    params: Vec<ScalarType>,
    return_type: ScalarType,
}

#[derive(Clone, Copy, Debug)]
struct Binding {
    slot: usize,
    ty: ScalarType,
    mutable: bool,
}

pub fn lower(program: &Program) -> Result<Module, Vec<String>> {
    let mut errors = Vec::new();
    let mut signatures = HashMap::new();

    for item in &program.items {
        match item {
            Item::Fn(function) => {
                if !function.attrs.is_empty() {
                    errors.push(format!(
                        "backend ASM: los atributos de '{}' todavía no tienen representación IR",
                        function.name
                    ));
                }
                if function.is_async {
                    errors.push(format!(
                        "backend ASM: la función '{}' es async y no está soportada",
                        function.name
                    ));
                }
                if !function.generics.is_empty() {
                    errors.push(format!(
                        "backend ASM: la función '{}' es genérica y no está soportada",
                        function.name
                    ));
                }
                if function.from.is_some() {
                    errors.push(format!(
                        "backend ASM: from en '{}' no tiene representación en la IR escalar",
                        function.name
                    ));
                }

                let mut params = Vec::new();
                for param in &function.params {
                    if !matches!(param.mode, Mode::Read) {
                        errors.push(format!(
                            "backend ASM: el parámetro '{}' de '{}' usa mut/own y no tiene lowering de préstamos en esta IR",
                            param.name, function.name
                        ));
                    }
                    match param.ty.as_ref().and_then(|ty| scalar_type(ty).ok()) {
                        Some(ty) if ty != ScalarType::Unit => params.push(ty),
                        _ => errors.push(format!(
                            "backend ASM: parámetro '{}' de '{}' no es un escalar Int o Bool",
                            param.name, function.name
                        )),
                    }
                }
                let return_type = match function.ret.as_ref() {
                    Some(ty) => match scalar_type(ty) {
                        Ok(ty) => ty,
                        Err(error) => {
                            errors
                                .push(format!("backend ASM: función '{}': {error}", function.name));
                            ScalarType::Unit
                        }
                    },
                    None => ScalarType::Unit,
                };
                if function.name == "main"
                    && (!params.is_empty()
                        || !matches!(return_type, ScalarType::Unit | ScalarType::Int))
                {
                    errors.push(
                        "backend ASM: main debe recibir cero parámetros y retornar Unit o Int"
                            .to_string(),
                    );
                }
                if params.len() > 6 {
                    errors.push(format!("backend ASM: '{}' tiene más de seis parámetros; la primera ABI solo admite seis", function.name));
                }
                if signatures
                    .insert(
                        function.name.clone(),
                        Signature {
                            params,
                            return_type,
                        },
                    )
                    .is_some()
                {
                    errors.push(format!(
                        "backend ASM: función duplicada '{}'",
                        function.name
                    ));
                }
            }
            Item::Import(_) => errors.push(
                "backend ASM: los imports de biblioteca todavía no tienen runtime nativo".into(),
            ),
            Item::Extern(external) => errors.push(format!(
                "backend ASM: no se admite FFI '{}' en esta etapa; no se mezclan backends",
                external.module
            )),
            Item::Struct(decl) => errors.push(format!(
                "backend ASM: struct '{}' todavía no tiene layout nativo implementado",
                decl.name
            )),
            Item::Enum(decl) => errors.push(format!(
                "backend ASM: enum '{}' todavía no tiene layout nativo implementado",
                decl.name
            )),
            Item::Trait(decl) => errors.push(format!(
                "backend ASM: trait '{}' todavía no tiene despacho nativo implementado",
                decl.name
            )),
            Item::Impl(decl) => errors.push(format!(
                "backend ASM: impl de '{}' todavía no tiene despacho nativo implementado",
                decl.target.name
            )),
        }
    }

    if !signatures.contains_key("main") {
        errors.push("backend ASM: falta fn main()".into());
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let mut functions = Vec::new();
    for item in &program.items {
        if let Item::Fn(function) = item {
            let signature = signatures
                .get(&function.name)
                .expect("firma recogida en primera pasada");
            match FunctionLowerer::new(function, signature, &signatures).lower() {
                Ok(lowered) => functions.push(lowered),
                Err(mut function_errors) => errors.append(&mut function_errors),
            }
        }
    }
    if errors.is_empty() {
        Ok(Module { functions })
    } else {
        Err(errors)
    }
}

fn scalar_type(ty: &TypeRef) -> Result<ScalarType, String> {
    if !ty.args.is_empty() {
        return Err(format!("el tipo '{}' es compuesto", ty.name));
    }
    match ty.name.as_str() {
        "Int" => Ok(ScalarType::Int),
        "Bool" => Ok(ScalarType::Bool),
        "Unit" => Ok(ScalarType::Unit),
        other => Err(format!(
            "el tipo '{other}' no pertenece al subconjunto escalar inicial (Int, Bool, Unit)"
        )),
    }
}

struct FunctionLowerer<'a> {
    function: &'a FnDecl,
    signature: &'a Signature,
    signatures: &'a HashMap<String, Signature>,
    locals: Vec<ScalarType>,
    scopes: Vec<HashMap<String, Binding>>,
    loop_depth: usize,
    errors: Vec<String>,
}

impl<'a> FunctionLowerer<'a> {
    fn new(
        function: &'a FnDecl,
        signature: &'a Signature,
        signatures: &'a HashMap<String, Signature>,
    ) -> Self {
        let mut lowerer = Self {
            function,
            signature,
            signatures,
            locals: Vec::new(),
            scopes: vec![HashMap::new()],
            loop_depth: 0,
            errors: Vec::new(),
        };
        for (index, param) in function.params.iter().enumerate() {
            let ty = signature.params[index];
            lowerer.locals.push(ty);
            lowerer.scopes[0].insert(
                param.name.clone(),
                Binding {
                    slot: index,
                    ty,
                    mutable: !matches!(param.mode, Mode::Read),
                },
            );
        }
        lowerer
    }

    fn lower(mut self) -> Result<Function, Vec<String>> {
        let body = match &self.function.body {
            Some(body) => body,
            None => {
                return Err(vec![format!(
                    "backend ASM: '{}' no tiene cuerpo",
                    self.function.name
                )])
            }
        };
        let lowered_body = self.lower_block(body);
        if self.signature.return_type != ScalarType::Unit && !always_returns(&lowered_body) {
            self.errors.push(format!(
                "backend ASM: '{}' debe retornar explícitamente en todos los caminos",
                self.function.name
            ));
        }
        if self.errors.is_empty() {
            Ok(Function {
                name: self.function.name.clone(),
                params: self.signature.params.clone(),
                return_type: self.signature.return_type,
                locals: self.locals,
                body: lowered_body,
            })
        } else {
            Err(self.errors)
        }
    }

    fn lower_block(&mut self, statements: &[Stmt]) -> Vec<Statement> {
        let mut lowered = Vec::new();
        for statement in statements {
            if let Some(statement) = self.lower_statement(statement) {
                lowered.push(statement);
            }
        }
        lowered
    }

    fn lower_statement(&mut self, statement: &Stmt) -> Option<Statement> {
        match &statement.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                value,
            } => {
                let value = self.lower_expression(value)?;
                if value.ty == ScalarType::Unit {
                    self.errors.push(format!(
                        "backend ASM (línea {}): no se puede almacenar Unit en '{}'",
                        statement.line, name
                    ));
                    return None;
                }
                if let Some(annotation) = ty {
                    match scalar_type(annotation) {
                        Ok(expected) if expected == value.ty => {}
                        Ok(_) => self.errors.push(format!(
                            "backend ASM (línea {}): tipo declarado incompatible para '{}'",
                            statement.line, name
                        )),
                        Err(error) => self
                            .errors
                            .push(format!("backend ASM (línea {}): {error}", statement.line)),
                    }
                }
                if self
                    .scopes
                    .last()
                    .is_some_and(|scope| scope.contains_key(name))
                {
                    self.errors.push(format!(
                        "backend ASM (línea {}): redeclaración de '{}' en el mismo ámbito",
                        statement.line, name
                    ));
                    return None;
                }
                let slot = self.locals.len();
                self.locals.push(value.ty);
                self.scopes
                    .last_mut()
                    .expect("siempre hay un ámbito")
                    .insert(
                        name.clone(),
                        Binding {
                            slot,
                            ty: value.ty,
                            mutable: *mutable,
                        },
                    );
                Some(Statement::Declare { slot, value })
            }
            StmtKind::Assign { target, value } => {
                let Expr::Name(name) = target else {
                    self.errors.push(format!(
                        "backend ASM (línea {}): solo se admite asignación a variables escalares",
                        statement.line
                    ));
                    return None;
                };
                let Some(binding) = self.lookup(name) else {
                    self.errors.push(format!(
                        "backend ASM (línea {}): variable '{}' no encontrada",
                        statement.line, name
                    ));
                    return None;
                };
                if !binding.mutable {
                    self.errors.push(format!(
                        "backend ASM (línea {}): '{}' no es mutable",
                        statement.line, name
                    ));
                }
                let value = self.lower_expression(value)?;
                if value.ty != binding.ty {
                    self.errors.push(format!(
                        "backend ASM (línea {}): asignación incompatible para '{}'",
                        statement.line, name
                    ));
                }
                Some(Statement::Assign {
                    slot: binding.slot,
                    value,
                })
            }
            StmtKind::Return(value) => {
                let value = match value {
                    Some(value) => {
                        let value = self.lower_expression(value)?;
                        if value.ty != self.signature.return_type {
                            self.errors.push(format!(
                                "backend ASM (línea {}): tipo de retorno incompatible en '{}'",
                                statement.line, self.function.name
                            ));
                        }
                        Some(value)
                    }
                    None => {
                        if self.signature.return_type != ScalarType::Unit {
                            self.errors.push(format!(
                                "backend ASM (línea {}): '{}' debe retornar un valor",
                                statement.line, self.function.name
                            ));
                        }
                        None
                    }
                };
                Some(Statement::Return(value))
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut lowered_branches = Vec::new();
                for (condition, body) in branches {
                    let condition = self.lower_expression(condition)?;
                    if condition.ty != ScalarType::Bool {
                        self.errors.push(format!(
                            "backend ASM (línea {}): la condición de if debe ser Bool",
                            statement.line
                        ));
                    }
                    self.scopes.push(HashMap::new());
                    let body = self.lower_block(body);
                    self.scopes.pop();
                    lowered_branches.push((condition, body));
                }
                let else_body = else_body.as_ref().map(|body| {
                    self.scopes.push(HashMap::new());
                    let body = self.lower_block(body);
                    self.scopes.pop();
                    body
                });
                Some(Statement::If {
                    branches: lowered_branches,
                    else_body,
                })
            }
            StmtKind::While { cond, body } => {
                let condition = self.lower_expression(cond)?;
                if condition.ty != ScalarType::Bool {
                    self.errors.push(format!(
                        "backend ASM (línea {}): la condición de while debe ser Bool",
                        statement.line
                    ));
                }
                self.loop_depth += 1;
                self.scopes.push(HashMap::new());
                let body = self.lower_block(body);
                self.scopes.pop();
                self.loop_depth -= 1;
                Some(Statement::While { condition, body })
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.errors.push(format!(
                        "backend ASM (línea {}): break fuera de un bucle",
                        statement.line
                    ));
                    None
                } else {
                    Some(Statement::Break)
                }
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.errors.push(format!(
                        "backend ASM (línea {}): continue fuera de un bucle",
                        statement.line
                    ));
                    None
                } else {
                    Some(Statement::Continue)
                }
            }
            StmtKind::Expr(expression) => {
                self.lower_expression(expression).map(Statement::Evaluate)
            }
            StmtKind::For { .. } => {
                self.errors.push(format!(
                    "backend ASM (línea {}): for todavía no está soportado",
                    statement.line
                ));
                None
            }
            StmtKind::Match { .. } => {
                self.errors.push(format!(
                    "backend ASM (línea {}): match todavía no está soportado",
                    statement.line
                ));
                None
            }
        }
    }

    fn lower_expression(&mut self, expression: &Expr) -> Option<Expression> {
        match expression {
            Expr::Lit(Literal::Int(value)) => Some(Expression {
                ty: ScalarType::Int,
                kind: ExpressionKind::Int(*value),
            }),
            Expr::Lit(Literal::Bool(value)) => Some(Expression {
                ty: ScalarType::Bool,
                kind: ExpressionKind::Bool(*value),
            }),
            Expr::Lit(Literal::Float(_)) | Expr::Lit(Literal::Str(_)) => {
                self.errors.push(
                    "backend ASM: Float y String todavía no tienen representación nativa".into(),
                );
                None
            }
            Expr::Name(name) => match self.lookup(name) {
                Some(binding) => Some(Expression {
                    ty: binding.ty,
                    kind: ExpressionKind::Local(binding.slot),
                }),
                None => {
                    self.errors.push(format!(
                        "backend ASM: '{}' no es una variable escalar local",
                        name
                    ));
                    None
                }
            },
            Expr::Unary { op, expr } => {
                let value = self.lower_expression(expr)?;
                let ty = match op {
                    UnOp::Neg if value.ty == ScalarType::Int => ScalarType::Int,
                    UnOp::Not if value.ty == ScalarType::Bool => ScalarType::Bool,
                    _ => {
                        self.errors.push(
                            "backend ASM: operador unario incompatible con su operando".into(),
                        );
                        return None;
                    }
                };
                Some(Expression {
                    ty,
                    kind: ExpressionKind::Unary {
                        op: *op,
                        value: Box::new(value),
                    },
                })
            }
            Expr::Binary { op, lhs, rhs } => {
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    self.errors.push("backend ASM: / y % se rechazan hasta definir la semántica de división por cero y desbordamiento".into());
                    return None;
                }
                let left = self.lower_expression(lhs)?;
                let right = self.lower_expression(rhs)?;
                let ty = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul
                        if left.ty == ScalarType::Int && right.ty == ScalarType::Int =>
                    {
                        ScalarType::Int
                    }
                    BinOp::And | BinOp::Or
                        if left.ty == ScalarType::Bool && right.ty == ScalarType::Bool =>
                    {
                        ScalarType::Bool
                    }
                    BinOp::Eq | BinOp::Ne if left.ty == right.ty => ScalarType::Bool,
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                        if left.ty == ScalarType::Int && right.ty == ScalarType::Int =>
                    {
                        ScalarType::Bool
                    }
                    _ => {
                        self.errors.push(
                            "backend ASM: operación binaria fuera del subconjunto escalar".into(),
                        );
                        return None;
                    }
                };
                Some(Expression {
                    ty,
                    kind: ExpressionKind::Binary {
                        op: *op,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                })
            }
            Expr::Call { callee, args } => {
                let Expr::Name(name) = callee.as_ref() else {
                    self.errors
                        .push("backend ASM: solo se admiten llamadas directas a funciones".into());
                    return None;
                };
                let mut lowered_args = Vec::new();
                for arg in args {
                    if arg.mutable {
                        self.errors.push(
                            "backend ASM: argumentos mut no tienen lowering de préstamo en esta IR"
                                .into(),
                        );
                        return None;
                    }
                    let value = self.lower_expression(&arg.value)?;
                    lowered_args.push(value);
                }
                if name == "print" {
                    if lowered_args.len() != 1
                        || !matches!(
                            lowered_args.first().map(|arg| arg.ty),
                            Some(ScalarType::Int | ScalarType::Bool)
                        )
                    {
                        self.errors
                            .push("backend ASM: print solo admite un argumento Int o Bool".into());
                        return None;
                    }
                    let value = lowered_args.remove(0);
                    return Some(Expression {
                        ty: ScalarType::Unit,
                        kind: ExpressionKind::Print(Box::new(value)),
                    });
                }
                let Some(signature) = self.signatures.get(name) else {
                    self.errors.push(format!(
                        "backend ASM: llamada a función '{}' sin firma escalar conocida",
                        name
                    ));
                    return None;
                };
                if lowered_args.len() != signature.params.len()
                    || lowered_args
                        .iter()
                        .zip(&signature.params)
                        .any(|(arg, expected)| arg.ty != *expected)
                {
                    self.errors.push(format!(
                        "backend ASM: argumentos incompatibles para '{}'",
                        name
                    ));
                    return None;
                }
                Some(Expression {
                    ty: signature.return_type,
                    kind: ExpressionKind::Call {
                        name: name.clone(),
                        args: lowered_args,
                    },
                })
            }
            Expr::Field { .. }
            | Expr::Index { .. }
            | Expr::Try(_)
            | Expr::Await(_)
            | Expr::Lambda { .. }
            | Expr::List(_)
            | Expr::Map(_) => {
                self.errors.push("backend ASM: campos, índices, Result/Option, closures y colecciones todavía no están soportados".into());
                None
            }
        }
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }
}

fn always_returns(statements: &[Statement]) -> bool {
    match statements.last() {
        Some(Statement::Return(_)) => true,
        Some(Statement::If {
            branches,
            else_body: Some(else_body),
        }) => {
            !branches.is_empty()
                && branches.iter().all(|(_, body)| always_returns(body))
                && always_returns(else_body)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    fn parse(source: &str) -> Program {
        let tokens = Lexer::new(source).tokenize().unwrap();
        Parser::new(tokens).parse_program().unwrap()
    }

    #[test]
    fn lowera_funciones_y_control_escalar() {
        let program = parse("fn add(a: Int, b: Int) -> Int:\n    return a + b\n\nfn main() -> Int:\n    var n = add(20, 22)\n    if n == 42:\n        print(n)\n    else:\n        print(0)\n    return 0\n");
        let ir = lower(&program).unwrap();
        assert_eq!(ir.functions.len(), 2);
        assert_eq!(
            ir.functions[0].params,
            vec![ScalarType::Int, ScalarType::Int]
        );
    }

    #[test]
    fn rechaza_tipos_propietarios_y_ffi_sin_degradarlos() {
        let program = parse("fn main():\n    var text = \"no es un entero\"\n    print(text)\n");
        assert!(lower(&program)
            .unwrap_err()
            .iter()
            .any(|error| error.contains("String")));
    }

    #[test]
    fn rechaza_division_hasta_definir_su_semantica() {
        let program = parse("fn main() -> Int:\n    return 4 / 2\n");
        assert!(lower(&program)
            .unwrap_err()
            .iter()
            .any(|error| error.contains("división por cero")));
    }
}
