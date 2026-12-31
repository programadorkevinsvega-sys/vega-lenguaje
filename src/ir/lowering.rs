use std::collections::HashMap;

use crate::ast::{
    BinOp, Expr, FnDecl, Item, Literal, Mode, Program, Stmt, StmtKind, TypeRef, UnOp,
};

use super::*;

mod expressions;
mod statements;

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

pub(crate) fn lower(program: &Program) -> Result<Module, Vec<String>> {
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
}

impl<'a> FunctionLowerer<'a> {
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
#[path = "lowering/tests.rs"]
mod tests;
