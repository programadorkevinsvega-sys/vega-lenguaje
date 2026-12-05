//! Backend x86-64 System V/Linux. Emite GNU assembler AT&T directamente
//! desde la IR tipada; nunca genera ni analiza código C.
use std::collections::HashMap;

#[cfg(test)]
use crate::ast::{BinOp, UnOp};
#[cfg(test)]
use crate::ir::{self, Expression, ExpressionKind, Function, Module, ScalarType, Statement};

const ARG_REGS: [&str; 6] = ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9"];

#[cfg(test)]
pub fn generate(program: &crate::ast::Program) -> Result<String, Vec<String>> {
    let module = ir::lower(program)?;
    generate_ir(&module)
}


/// Emite ensamblador directamente desde la IR frontend y el CFG de ownership
/// verificados. Esta ruta no vuelve a recorrer el AST ni la IR escalar histórica.
/// Backend entry point that receives the same concrete Drop plans as C.
/// x86-64 ASM currently implements only scalar Copy values, so any owner plan
/// is rejected rather than bypassing verified destruction semantics.
pub fn generate_verified_with_drop_plans(
    module: &crate::verified_ir::Module,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    if module.frontend.as_ref().is_some_and(|frontend| {
        frontend.declarations.iter().any(|declaration| {
            declaration.kind == crate::verified_ir::FrontendDeclarationKind::Extern
        })
    }) {
        return Err(vec![
            "backend ASM: no se admite FFI ni bloques extern en esta etapa".into(),
        ]);
    }
    if !drop_plans.is_empty() {
        let roots = drop_plans.keys().map(|root| format!("{root:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(vec![format!(
            "backend ASM: no puede bajar Drop glue propietario; planes requeridos: {roots}"
        )]);
    }
    let lowered = crate::verified_ir::lower_scalar_frontend(module).map_err(|errors| {
        errors.into_iter().map(|error| format!(
            "backend ASM: lowering SSA de '{}' falló: {}",
            error.function, error.message
        )).collect::<Vec<_>>()
    })?;
    generate_low_level_verified(&lowered)
}

pub fn generate_verified(module: &crate::verified_ir::Module) -> Result<String, Vec<String>> {
    use crate::verified_ir::{FrontendDeclarationKind, ParamMode, Type};

    let Some(frontend) = module.frontend.as_ref() else {
        return Err(vec!["backend ASM: falta el frontend verificado de Vega".into()]);
    };
    if !module.functions.is_empty() {
        return Err(vec!["backend ASM: no se admiten funciones low-level mezcladas con el CFG frontend".into()]);
    }
    if frontend.declarations.iter().any(|declaration| {
        declaration.kind == FrontendDeclarationKind::Extern
    }) {
        return Err(vec![
            "backend ASM: no se admite FFI ni bloques extern en esta etapa".into(),
        ]);
    }
    if !frontend.declarations.is_empty() {
        return Err(frontend.declarations.iter().map(|declaration| {
            let kind = match declaration.kind {
                FrontendDeclarationKind::Import => "import",
                FrontendDeclarationKind::Struct => "struct",
                FrontendDeclarationKind::Enum => "enum",
                FrontendDeclarationKind::Trait => "trait",
                FrontendDeclarationKind::Impl => "impl",
                FrontendDeclarationKind::Extern => unreachable!("extern ya se rechazó arriba"),
            };
            format!("backend ASM: {kind} '{}' todavía no tiene representación nativa verificada", declaration.name)
        }).collect());
    }
    if !frontend.borrow_contracts.is_empty() {
        return Err(vec!["backend ASM: los contratos externos from no tienen lowering nativo en esta etapa".into()]);
    }
    if frontend.functions.is_empty() {
        return Err(vec!["backend ASM: el módulo no contiene funciones Vega".into()]);
    }

    let mut signatures = HashMap::new();
    let mut symbols = HashMap::new();
    let mut used_symbols = HashMap::new();
    let mut errors = Vec::new();

    for function in &frontend.functions {
        if function.is_async {
            errors.push(format!("backend ASM: la función '{}' es async y no está soportada", function.name));
        }
        if !function.generic_params.is_empty() || !function.generic_bounds.is_empty() {
            errors.push(format!("backend ASM: la función '{}' es genérica y no está soportada", function.name));
        }
        if !function.attributes.is_empty() {
            errors.push(format!("backend ASM: los atributos de '{}' todavía no tienen lowering nativo", function.name));
        }
        if function.return_origin.is_some() {
            errors.push(format!("backend ASM: el retorno prestado de '{}' no está soportado", function.name));
        }

        let return_type = match asm_scalar_type(&function.return_type) {
            Some(ty) => ty,
            None => {
                errors.push(format!(
                    "backend ASM: retorno de '{}' fuera del subconjunto Int, Bool y Unit: {:?}",
                    function.name, function.return_type
                ));
                BackendScalarType::Unit
            }
        };
        let mut params = Vec::with_capacity(function.params.len());
        for parameter in &function.params {
            if parameter.mode != ParamMode::Read {
                errors.push(format!(
                    "backend ASM: el parámetro LocalId {} de '{}' usa {:?}; solo se admiten parámetros read",
                    parameter.local.0, function.name, parameter.mode
                ));
            }
            match function.locals.get(parameter.local.0 as usize) {
                Some(local) => match asm_scalar_type(&local.ty) {
                    Some(ty) if ty != BackendScalarType::Unit => params.push(ty),
                    _ => errors.push(format!(
                        "backend ASM: parámetro '{}' de '{}' no es un escalar Int o Bool",
                        local.name, function.name
                    )),
                },
                None => errors.push(format!(
                    "backend ASM: parámetro inexistente LocalId {} en '{}'",
                    parameter.local.0, function.name
                )),
            }
        }
        for local in &function.locals {
            if asm_scalar_type(&local.ty).is_none() || local.ty == Type::Unit {
                errors.push(format!(
                    "backend ASM: local '{}' de '{}' requiere un tipo o recurso sin representación escalar: {:?}",
                    local.name, function.name, local.ty
                ));
            }
        }
        if params.len() > ARG_REGS.len() {
            errors.push(format!("backend ASM: '{}' tiene más de seis parámetros", function.name));
        }
        if function.name == "main"
            && (!params.is_empty() || !matches!(return_type, BackendScalarType::Unit | BackendScalarType::Int))
        {
            errors.push("backend ASM: main debe recibir cero parámetros y retornar Unit o Int".to_string());
        }
        if signatures.insert(function.name.clone(), VerifiedAsmSignature { params, return_type }).is_some() {
            errors.push(format!("backend ASM: función duplicada '{}'", function.name));
        }
        let asm_symbol = symbol(&function.name);
        if symbols.insert(function.name.clone(), asm_symbol.clone()).is_some()
            || used_symbols.insert(asm_symbol, function.name.clone()).is_some()
        {
            errors.push(format!("backend ASM: colisión de símbolo para '{}'", function.name));
        }

        for block in &function.ownership_cfg.blocks {
            for event in block.events() {
                if !matches!(
                    event,
                    crate::ownership_cfg::OwnershipEvent::Init { .. }
                        | crate::ownership_cfg::OwnershipEvent::Read { .. }
                ) {
                    errors.push(format!(
                        "backend ASM: evento de ownership {:?} en '{}' no pertenece al subconjunto escalar Copy",
                        event, function.name
                    ));
                }
            }
        }
        if function.ownership_cfg.blocks.is_empty() {
            errors.push(format!("backend ASM: '{}' no tiene CFG de ownership", function.name));
        }
    }
    if !symbols.contains_key("main") {
        errors.push("backend ASM: falta fn main()".into());
    }
    if !errors.is_empty() {
        errors.sort();
        errors.dedup();
        return Err(errors);
    }

    let mut output = String::from(
        ".section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_bool:\n    .string \"%d\\n\"\n.text\n"
    );
    for (index, function) in frontend.functions.iter().enumerate() {
        let name = &symbols[&function.name];
        let mut emitter = CfgEmitter::new(function, index, &symbols, &signatures);
        emitter.emit().map_err(|error| vec![error])?;
        output.push_str(&format!("\n.globl {name}\n.type {name}, @function\n{name}:\n"));
        output.push_str(&emitter.out);
        output.push_str(&format!(
            "{}:\n    leave\n    ret\n.size {name}, .-{name}\n",
            emitter.return_label
        ));
    }
    output.push_str("\n.section .note.GNU-stack,\"\",@progbits\n");
    Ok(output)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackendScalarType {
    Int,
    Bool,
    Unit,
}

#[derive(Clone, Debug)]
struct VerifiedAsmSignature {
    params: Vec<BackendScalarType>,
    return_type: BackendScalarType,
}

fn asm_scalar_type(ty: &crate::verified_ir::Type) -> Option<BackendScalarType> {
    match ty {
        crate::verified_ir::Type::I64 => Some(BackendScalarType::Int),
        crate::verified_ir::Type::Bool => Some(BackendScalarType::Bool),
        crate::verified_ir::Type::Unit => Some(BackendScalarType::Unit),
        _ => None,
    }
}

struct CfgEmitter<'a> {
    function: &'a crate::verified_ir::FrontendFunction,
    function_index: usize,
    symbols: &'a HashMap<String, String>,
    signatures: &'a HashMap<String, VerifiedAsmSignature>,
    out: String,
    stack_depth: usize,
    return_label: String,
}

impl<'a> CfgEmitter<'a> {
    fn new(
        function: &'a crate::verified_ir::FrontendFunction,
        function_index: usize,
        symbols: &'a HashMap<String, String>,
        signatures: &'a HashMap<String, VerifiedAsmSignature>,
    ) -> Self {
        Self {
            function,
            function_index,
            symbols,
            signatures,
            out: String::new(),
            stack_depth: 0,
            return_label: format!(".Lvega_{function_index}_return"),
        }
    }

    fn line(&mut self, value: &str) {
        self.out.push_str(value);
        self.out.push('\n');
    }

    fn block_label(&self, block: u32) -> String {
        format!(".Lvega_{}_block_{block}", self.function_index)
    }

    fn local_offset(local: crate::verified_ir::LocalId) -> isize {
        offset(local.0 as usize)
    }

    fn emit(&mut self) -> Result<(), String> {
        self.line("    pushq %rbp");
        self.line("    movq %rsp, %rbp");
        let frame_bytes = self.function.locals.len().saturating_mul(8).div_ceil(16) * 16;
        if frame_bytes != 0 {
            self.line(&format!("    subq ${frame_bytes}, %rsp"));
        }
        for (index, parameter) in self.function.params.iter().enumerate() {
            let register = ARG_REGS.get(index)
                .ok_or_else(|| "backend ASM: más de seis parámetros".to_string())?;
            self.line(&format!(
                "    movq {register}, {}(%rbp)",
                Self::local_offset(parameter.local)
            ));
        }

        for block in &self.function.ownership_cfg.blocks {
            self.line(&format!("{}:", self.block_label(block.id)));
            for instruction in &block.instructions {
                match instruction {
                    crate::ownership_cfg::OwnershipInstruction::Event(_) => {}
                    crate::ownership_cfg::OwnershipInstruction::Operation(operation) => {
                        self.emit_operation(operation)?;
                    }
                }
            }
            match &block.terminator {
                crate::ownership_cfg::OwnershipTerminator::Jump(target) => {
                    self.line(&format!("    jmp {}", self.block_label(*target)));
                }
                crate::ownership_cfg::OwnershipTerminator::Branch {
                    condition, then_block, else_block,
                } => {
                    let condition_type = self.emit_expression(*condition)?;
                    if condition_type != BackendScalarType::Bool {
                        return Err(format!("backend ASM: Branch no Bool en '{}'", self.function.name));
                    }
                    self.line("    testq %rax, %rax");
                    self.line(&format!("    jne {}", self.block_label(*then_block)));
                    self.line(&format!("    jmp {}", self.block_label(*else_block)));
                }
                crate::ownership_cfg::OwnershipTerminator::Return(value) => {
                    match value {
                        Some(value) => { self.emit_expression(*value)?; }
                        None => self.line("    xorl %eax, %eax"),
                    }
                    self.line(&format!("    jmp {}", self.return_label));
                }
                crate::ownership_cfg::OwnershipTerminator::Unreachable => self.line("    ud2"),
                crate::ownership_cfg::OwnershipTerminator::ForNext { .. } => {
                    return Err(format!("backend ASM: ForNext todavía no tiene lowering nativo en '{}'", self.function.name));
                }
                crate::ownership_cfg::OwnershipTerminator::Match { .. } => {
                    return Err(format!("backend ASM: Match todavía no tiene lowering nativo en '{}'", self.function.name));
                }
                crate::ownership_cfg::OwnershipTerminator::Try { .. }
                | crate::ownership_cfg::OwnershipTerminator::Propagate { .. } => {
                    return Err(format!("backend ASM: propagación Result/Option no tiene lowering nativo en '{}'", self.function.name));
                }
            }
            if self.stack_depth != 0 {
                return Err(format!(
                    "backend ASM: pila desequilibrada dentro del bloque {} de '{}'",
                    block.id, self.function.name
                ));
            }
        }
        Ok(())
    }

    fn emit_operation(
        &mut self,
        operation: &crate::ownership_cfg::OwnershipOperation,
    ) -> Result<(), String> {
        use crate::ownership_cfg::OwnershipOperation as Op;
        match operation {
            Op::Declare { local, value } | Op::AssignLocal { local, value } => {
                let value_type = self.emit_expression(*value)?;
                let local_type = self.local_type(*local)?;
                if value_type != local_type {
                    return Err(format!(
                        "backend ASM: asignación de tipo incompatible a LocalId {} en '{}'",
                        local.0, self.function.name
                    ));
                }
                if let Op::AssignLocal { .. } = operation {
                    let declaration = self.function.locals.get(local.0 as usize)
                        .ok_or_else(|| format!("backend ASM: LocalId {} inexistente", local.0))?;
                    if !declaration.mutable {
                        return Err(format!("backend ASM: '{}' no es mutable", declaration.name));
                    }
                }
                self.line(&format!("    movq %rax, {}(%rbp)", Self::local_offset(*local)));
            }
            // Invoke es un punto de secuencia para el harness de ownership.
            // ASM sigue emitiendo llamadas escalares desde la expresión tipada
            // cuando baja la operación envolvente; no amplía aquí su alcance.
            Op::Invoke { .. } => {}
            Op::Evaluate(value) => { self.emit_expression(*value)?; }
            Op::AssignPlace { .. } => {
                return Err(format!("backend ASM: asignación proyectada no soportada en '{}'", self.function.name));
            }
        }
        Ok(())
    }

    fn local_type(&self, local: crate::verified_ir::LocalId) -> Result<BackendScalarType, String> {
        let declaration = self.function.locals.get(local.0 as usize)
            .ok_or_else(|| format!("backend ASM: LocalId {} inexistente", local.0))?;
        asm_scalar_type(&declaration.ty)
            .ok_or_else(|| format!("backend ASM: tipo no escalar en local '{}'", declaration.name))
    }

    fn expression_type(&self, value: crate::verified_ir::ValueId) -> Result<BackendScalarType, String> {
        let expression = self.function.expressions.get(value.0 as usize)
            .filter(|expression| expression.id == value)
            .ok_or_else(|| format!("backend ASM: ValueId {} inexistente", value.0))?;
        asm_scalar_type(&expression.ty)
            .ok_or_else(|| format!("backend ASM: tipo {:?} sin representación escalar en '{}'", expression.ty, self.function.name))
    }

    fn emit_expression(
        &mut self,
        value: crate::verified_ir::ValueId,
    ) -> Result<BackendScalarType, String> {
        use crate::verified_ir::{FrontendCallable, FrontendExpressionKind as Expr};
        let expression = self.function.expressions.get(value.0 as usize)
            .filter(|expression| expression.id == value)
            .cloned()
            .ok_or_else(|| format!("backend ASM: ValueId {} inexistente", value.0))?;
        let result_type = asm_scalar_type(&expression.ty)
            .ok_or_else(|| format!("backend ASM: tipo {:?} sin representación escalar en '{}'", expression.ty, self.function.name))?;

        match expression.kind {
            Expr::Bool(value) => self.line(&format!("    movq ${}, %rax", i32::from(value))),
            Expr::I64(value) => self.line(&format!("    movabsq ${value}, %rax")),
            Expr::Local(local) => {
                let local_type = self.local_type(local)?;
                if local_type != result_type {
                    return Err(format!("backend ASM: tipo de local inconsistente en ValueId {}", value.0));
                }
                self.line(&format!("    movq {}(%rbp), %rax", Self::local_offset(local)));
            }
            Expr::Unary { op, operand } => {
                let operand_type = self.emit_expression(operand)?;
                match (op, operand_type, result_type) {
                    (crate::verified_ir::UnaryOp::Negate, BackendScalarType::Int, BackendScalarType::Int) => {
                        self.line("    negq %rax");
                    }
                    (crate::verified_ir::UnaryOp::Not, BackendScalarType::Bool, BackendScalarType::Bool) => {
                        self.line("    testq %rax, %rax");
                        self.line("    sete %al");
                        self.line("    movzbq %al, %rax");
                    }
                    _ => return Err(format!("backend ASM: Unary incompatible en ValueId {}", value.0)),
                }
            }
            Expr::Binary { op, left, right } => {
                self.emit_binary(value.0, op, left, right, result_type)?;
            }
            Expr::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } => {
                if receiver_mode.is_some()
                    || argument_modes.len() != arguments.len()
                    || argument_modes.iter().any(|mode| *mode != crate::verified_ir::ParamMode::Read)
                {
                    return Err(format!("backend ASM: llamada con modos ownership no soportados en ValueId {}", value.0));
                }
                let FrontendCallable::Named(name) = callee else {
                    return Err(format!("backend ASM: solo se admiten llamadas directas en ValueId {}", value.0));
                };
                if name == "print" {
                    if arguments.len() != 1 || result_type != BackendScalarType::Unit {
                        return Err("backend ASM: print requiere un argumento escalar y retorno Unit".into());
                    }
                    let argument_type = self.emit_expression(arguments[0])?;
                    let format_label = match argument_type {
                        BackendScalarType::Int => ".Lvega_fmt_int",
                        BackendScalarType::Bool => ".Lvega_fmt_bool",
                        BackendScalarType::Unit => return Err("backend ASM: print(Unit) inválido".into()),
                    };
                    if let Some(expected) = expected_argument_types.first() {
                        if !matches!(expected, crate::verified_ir::Type::AnyRead)
                            && asm_scalar_type(expected) != Some(argument_type)
                        {
                            return Err("backend ASM: tipo de argumento incompatible para print".into());
                        }
                    }
                    self.line("    movq %rax, %rsi");
                    self.line(&format!("    leaq {format_label}(%rip), %rdi"));
                    self.line("    xorl %eax, %eax");
                    self.call("printf@PLT");
                    self.line("    xorl %eax, %eax");
                } else {
                    let signature = self.signatures.get(&name)
                        .ok_or_else(|| format!("backend ASM: llamada sin firma conocida a '{name}'"))?
                        .clone();
                    if arguments.len() != signature.params.len() || result_type != signature.return_type {
                        return Err(format!("backend ASM: aridad/retorno incompatible al llamar '{name}'"));
                    }
                    if expected_argument_types.len() != arguments.len()
                        || expected_argument_types.iter().zip(&signature.params).any(|(expected, actual)| {
                            asm_scalar_type(expected) != Some(*actual)
                        })
                    {
                        return Err(format!("backend ASM: tipos esperados incompatibles al llamar '{name}'"));
                    }
                    self.emit_arguments(&arguments, &signature.params)?;
                    let target = self.symbols.get(&name)
                        .ok_or_else(|| format!("backend ASM: símbolo ausente para '{name}'"))?
                        .clone();
                    self.call(&target);
                }
            }
            _ => return Err(format!(
                "backend ASM: expresión {:?} todavía no tiene lowering nativo",
                self.function.expressions[value.0 as usize].kind
            )),
        }
        Ok(result_type)
    }

    fn emit_binary(
        &mut self,
        value_id: u32,
        op: crate::verified_ir::FrontendBinaryOp,
        left: crate::verified_ir::ValueId,
        right: crate::verified_ir::ValueId,
        result_type: BackendScalarType,
    ) -> Result<(), String> {
        use crate::verified_ir::FrontendBinaryOp as Bin;
        if matches!(op, Bin::And | Bin::Or) {
            if result_type != BackendScalarType::Bool
                || self.expression_type(left)? != BackendScalarType::Bool
                || self.expression_type(right)? != BackendScalarType::Bool
            {
                return Err(format!("backend ASM: operación lógica no Bool en ValueId {value_id}"));
            }
            return self.emit_short_circuit(op, left, right);
        }

        let left_type = self.expression_type(left)?;
        let right_type = self.expression_type(right)?;
        match op {
            Bin::Add | Bin::Sub | Bin::Mul
                if left_type == BackendScalarType::Int && right_type == BackendScalarType::Int && result_type == BackendScalarType::Int => {}
            Bin::Eq | Bin::Ne if left_type == right_type && result_type == BackendScalarType::Bool => {}
            Bin::Lt | Bin::Le | Bin::Gt | Bin::Ge
                if left_type == BackendScalarType::Int && right_type == BackendScalarType::Int && result_type == BackendScalarType::Bool => {}
            Bin::Div | Bin::Rem => return Err("backend ASM: / y % no tienen lowering comprobado en esta etapa".into()),
            _ => return Err(format!("backend ASM: operación binaria incompatible en ValueId {value_id}")),
        }

        self.emit_expression(left)?;
        self.line("    pushq %rax");
        self.stack_depth += 8;
        self.emit_expression(right)?;
        self.line("    movq %rax, %rcx");
        self.line("    popq %rax");
        self.stack_depth -= 8;

        match op {
            Bin::Add => self.line("    addq %rcx, %rax"),
            Bin::Sub => self.line("    subq %rcx, %rax"),
            Bin::Mul => self.line("    imulq %rcx, %rax"),
            Bin::Eq | Bin::Ne | Bin::Lt | Bin::Le | Bin::Gt | Bin::Ge => {
                self.line("    cmpq %rcx, %rax");
                let instruction = match op {
                    Bin::Eq => "sete",
                    Bin::Ne => "setne",
                    Bin::Lt => "setl",
                    Bin::Le => "setle",
                    Bin::Gt => "setg",
                    Bin::Ge => "setge",
                    _ => unreachable!(),
                };
                self.line(&format!("    {instruction} %al"));
                self.line("    movzbq %al, %rax");
            }
            Bin::And | Bin::Or | Bin::Div | Bin::Rem => unreachable!(),
        }
        Ok(())
    }

    fn emit_short_circuit(
        &mut self,
        op: crate::verified_ir::FrontendBinaryOp,
        left: crate::verified_ir::ValueId,
        right: crate::verified_ir::ValueId,
    ) -> Result<(), String> {
        let short_label = format!(".Lvega_{}_logic_short_{}", self.function_index, left.0);
        let end_label = format!(".Lvega_{}_logic_end_{}", self.function_index, left.0);
        self.emit_expression(left)?;
        self.line("    testq %rax, %rax");
        if op == crate::verified_ir::FrontendBinaryOp::And {
            self.line(&format!("    je {short_label}"));
            self.emit_expression(right)?;
            self.line("    testq %rax, %rax");
            self.line("    setne %al");
            self.line("    movzbq %al, %rax");
            self.line(&format!("    jmp {end_label}"));
            self.line(&format!("{short_label}:"));
            self.line("    xorl %eax, %eax");
        } else {
            self.line(&format!("    jne {short_label}"));
            self.emit_expression(right)?;
            self.line("    testq %rax, %rax");
            self.line("    setne %al");
            self.line("    movzbq %al, %rax");
            self.line(&format!("    jmp {end_label}"));
            self.line(&format!("{short_label}:"));
            self.line("    movq $1, %rax");
        }
        self.line(&format!("{end_label}:"));
        Ok(())
    }

    fn emit_arguments(
        &mut self,
        args: &[crate::verified_ir::ValueId],
        expected: &[BackendScalarType],
    ) -> Result<(), String> {
        if args.len() > ARG_REGS.len() {
            return Err("backend ASM: máximo seis argumentos por llamada".into());
        }
        for (argument, expected_type) in args.iter().zip(expected) {
            let actual = self.emit_expression(*argument)?;
            if actual != *expected_type {
                return Err("backend ASM: tipo de argumento incompatible".into());
            }
            self.line("    pushq %rax");
            self.stack_depth += 8;
        }
        for index in (0..args.len()).rev() {
            self.line(&format!("    popq {}", ARG_REGS[index]));
            self.stack_depth -= 8;
        }
        Ok(())
    }

    fn call(&mut self, symbol: &str) {
        let pad = !self.stack_depth.is_multiple_of(16);
        if pad {
            self.line("    subq $8, %rsp");
        }
        self.line(&format!("    call {symbol}"));
        if pad {
            self.line("    addq $8, %rsp");
        }
    }
}

#[cfg(test)]
fn generate_ir(module: &Module) -> Result<String, Vec<String>> {
    let mut symbols = HashMap::new();
    let mut used_symbols = HashMap::new();
    for function in &module.functions {
        let asm_symbol = symbol(&function.name);
        if symbols.insert(function.name.clone(), asm_symbol.clone()).is_some()
            || used_symbols.insert(asm_symbol.clone(), function.name.clone()).is_some()
        {
            return Err(vec![format!("backend ASM: colisión de símbolo para '{}'", function.name)]);
        }
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }

    let mut output = String::from(
        ".section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_bool:\n    .string \"%d\\n\"\n.text\n"
    );
    for (index, function) in module.functions.iter().enumerate() {
        let name = &symbols[&function.name];
        let mut emitter = Emitter::new(function, index, &symbols);
        emitter.emit().map_err(|error| vec![error])?;
        output.push_str(&format!("\n.globl {name}\n.type {name}, @function\n{name}:\n"));
        output.push_str(&emitter.out);
        output.push_str(&format!(
            "{}:\n    leave\n    ret\n.size {name}, .-{name}\n",
            emitter.return_label
        ));
    }
    output.push_str("\n.section .note.GNU-stack,\"\",@progbits\n");
    Ok(output)
}

fn symbol(name: &str) -> String {
    if name == "main" {
        return "main".into();
    }
    let suffix = name
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' })
        .collect::<String>();
    format!("vega_{suffix}")
}

fn offset(slot: usize) -> isize {
    -8 * (slot as isize + 1)
}

#[cfg(test)]
struct Emitter<'a> {
    function: &'a Function,
    function_index: usize,
    symbols: &'a HashMap<String, String>,
    out: String,
    labels: usize,
    stack_depth: usize,
    loops: Vec<(String, String)>,
    return_label: String,
}

#[cfg(test)]
impl<'a> Emitter<'a> {
    fn new(
        function: &'a Function,
        function_index: usize,
        symbols: &'a HashMap<String, String>,
    ) -> Self {
        Self {
            function,
            function_index,
            symbols,
            out: String::new(),
            labels: 0,
            stack_depth: 0,
            loops: Vec::new(),
            return_label: format!(".Lvega_{function_index}_return"),
        }
    }

    fn line(&mut self, value: &str) {
        self.out.push_str(value);
        self.out.push('\n');
    }

    fn label(&mut self, kind: &str) -> String {
        let label = format!(".Lvega_{}_{}_{}", self.function_index, kind, self.labels);
        self.labels += 1;
        label
    }

    fn emit(&mut self) -> Result<(), String> {
        self.line("    pushq %rbp");
        self.line("    movq %rsp, %rbp");
        let frame_bytes = self.function.locals.len().saturating_mul(8).div_ceil(16) * 16;
        if frame_bytes != 0 {
            self.line(&format!(concat!("    subq $", "{}, %rsp"), frame_bytes));
        }

        for (index, _) in self.function.params.iter().enumerate() {
            let register = ARG_REGS
                .get(index)
                .ok_or_else(|| "backend ASM: más de seis parámetros".to_string())?;
            self.line(&format!("    movq {register}, {}(%rbp)", offset(index)));
        }
        for statement in &self.function.body {
            self.emit_statement(statement)?;
        }
        if self.stack_depth != 0 {
            return Err(format!(
                "backend ASM: pila desequilibrada en '{}'",
                self.function.name
            ));
        }
        if self.function.return_type == ScalarType::Unit {
            self.line("    xorl %eax, %eax");
        }
        Ok(())
    }

    fn emit_statement(&mut self, statement: &Statement) -> Result<(), String> {
        match statement {
            Statement::Declare { slot, value } | Statement::Assign { slot, value } => {
                self.emit_expression(value)?;
                self.line(&format!("    movq %rax, {}(%rbp)", offset(*slot)));
            }
            Statement::Evaluate(expression) => self.emit_expression(expression)?,
            Statement::Return(value) => {
                if let Some(expression) = value {
                    self.emit_expression(expression)?;
                } else {
                    self.line("    xorl %eax, %eax");
                }
                self.line(&format!("    jmp {}", self.return_label));
            }
            Statement::If { branches, else_body } => {
                let end = self.label("if_end");
                for (condition, body) in branches {
                    let next = self.label("if_next");
                    self.emit_expression(condition)?;
                    self.line("    testq %rax, %rax");
                    self.line(&format!("    je {next}"));
                    for item in body {
                        self.emit_statement(item)?;
                    }
                    self.line(&format!("    jmp {end}"));
                    self.line(&format!("{next}:"));
                }
                if let Some(body) = else_body {
                    for item in body {
                        self.emit_statement(item)?;
                    }
                }
                self.line(&format!("{end}:"));
            }
            Statement::While { condition, body } => {
                let start = self.label("while_start");
                let end = self.label("while_end");
                self.line(&format!("{start}:"));
                self.emit_expression(condition)?;
                self.line("    testq %rax, %rax");
                self.line(&format!("    je {end}"));
                self.loops.push((start.clone(), end.clone()));
                for item in body {
                    self.emit_statement(item)?;
                }
                self.loops.pop();
                self.line(&format!("    jmp {start}"));
                self.line(&format!("{end}:"));
            }
            Statement::Break => {
                let end = self
                    .loops
                    .last()
                    .ok_or_else(|| "backend ASM: break sin bucle".to_string())?
                    .1
                    .clone();
                self.line(&format!("    jmp {end}"));
            }
            Statement::Continue => {
                let start = self
                    .loops
                    .last()
                    .ok_or_else(|| "backend ASM: continue sin bucle".to_string())?
                    .0
                    .clone();
                self.line(&format!("    jmp {start}"));
            }
        }
        Ok(())
    }

    fn emit_expression(&mut self, expression: &Expression) -> Result<(), String> {
        match &expression.kind {
            ExpressionKind::Int(value) => {
                self.line(&format!(concat!("    movabsq $", "{}, %rax"), value));
            }
            ExpressionKind::Bool(value) => {
                self.line(&format!(
                    concat!("    movq $", "{}, %rax"),
                    i32::from(*value)
                ));
            }
            ExpressionKind::Local(slot) => {
                self.line(&format!("    movq {}(%rbp), %rax", offset(*slot)));
            }
            ExpressionKind::Unary { op, value } => {
                self.emit_expression(value)?;
                match op {
                    UnOp::Neg => self.line("    negq %rax"),
                    UnOp::Not => {
                        self.line("    testq %rax, %rax");
                        self.line("    sete %al");
                        self.line("    movzbq %al, %rax");
                    }
                }
            }
            ExpressionKind::Binary { op, left, right } => {
                self.emit_binary(*op, left, right)?;
            }
            ExpressionKind::Call { name, args } => {
                let symbol = self
                    .symbols
                    .get(name)
                    .ok_or_else(|| format!("backend ASM: símbolo ausente para '{name}'"))?
                    .clone();
                self.emit_arguments(args)?;
                self.call(&symbol);
            }
            ExpressionKind::Print(value) => {
                self.emit_expression(value)?;
                self.line("    movq %rax, %rsi");
                let format_label = match value.ty {
                    ScalarType::Int => ".Lvega_fmt_int",
                    ScalarType::Bool => ".Lvega_fmt_bool",
                    ScalarType::Unit => {
                        return Err("backend ASM: print(Unit) inválido".into());
                    }
                };
                self.line(&format!("    leaq {format_label}(%rip), %rdi"));
                self.line("    xorl %eax, %eax");
                self.call("printf@PLT");
                self.line("    xorl %eax, %eax");
            }
        }
        Ok(())
    }

    fn emit_binary(
        &mut self,
        op: BinOp,
        left: &Expression,
        right: &Expression,
    ) -> Result<(), String> {
        if matches!(op, BinOp::And | BinOp::Or) {
            return self.emit_short_circuit(op, left, right);
        }
        self.emit_expression(left)?;
        self.line("    pushq %rax");
        self.stack_depth += 8;
        self.emit_expression(right)?;
        self.line("    movq %rax, %rcx");
        self.line("    popq %rax");
        self.stack_depth -= 8;

        match op {
            BinOp::Add => self.line("    addq %rcx, %rax"),
            BinOp::Sub => self.line("    subq %rcx, %rax"),
            BinOp::Mul => self.line("    imulq %rcx, %rax"),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                self.line("    cmpq %rcx, %rax");
                let set_instruction = match op {
                    BinOp::Eq => "sete",
                    BinOp::Ne => "setne",
                    BinOp::Lt => "setl",
                    BinOp::Le => "setle",
                    BinOp::Gt => "setg",
                    BinOp::Ge => "setge",
                    _ => unreachable!(),
                };
                self.line(&format!("    {set_instruction} %al"));
                self.line("    movzbq %al, %rax");
            }
            _ => return Err("backend ASM: operación no válida en la IR escalar".into()),
        }
        Ok(())
    }

    fn emit_short_circuit(
        &mut self,
        op: BinOp,
        left: &Expression,
        right: &Expression,
    ) -> Result<(), String> {
        let short = self.label("logic_short");
        let end = self.label("logic_end");
        self.emit_expression(left)?;
        self.line("    testq %rax, %rax");
        if op == BinOp::And {
            self.line(&format!("    je {short}"));
            self.emit_expression(right)?;
            self.line("    testq %rax, %rax");
            self.line("    setne %al");
            self.line("    movzbq %al, %rax");
            self.line(&format!("    jmp {end}"));
            self.line(&format!("{short}:"));
            self.line("    xorl %eax, %eax");
        } else {
            self.line(&format!("    jne {short}"));
            self.emit_expression(right)?;
            self.line("    testq %rax, %rax");
            self.line("    setne %al");
            self.line("    movzbq %al, %rax");
            self.line(&format!("    jmp {end}"));
            self.line(&format!("{short}:"));
            self.line("    movq $1, %rax");
        }
        self.line(&format!("{end}:"));
        Ok(())
    }

    fn emit_arguments(&mut self, args: &[Expression]) -> Result<(), String> {
        if args.len() > ARG_REGS.len() {
            return Err("backend ASM: máximo seis argumentos por llamada en esta etapa".into());
        }
        for arg in args {
            self.emit_expression(arg)?;
            self.line("    pushq %rax");
            self.stack_depth += 8;
        }
        for index in (0..args.len()).rev() {
            self.line(&format!("    popq {}", ARG_REGS[index]));
            self.stack_depth -= 8;
        }
        Ok(())
    }

    fn call(&mut self, symbol: &str) {
        let pad = !self.stack_depth.is_multiple_of(16);
        if pad {
            self.line("    subq $8, %rsp");
        }
        self.line(&format!("    call {symbol}"));
        if pad {
            self.line("    addq $8, %rsp");
        }
    }
}


/// Emits the verified low-level block/SSA module. SSA values are spilled to
/// deterministic frame slots until a register allocator is implemented.
fn generate_low_level_verified(
    module: &crate::verified_ir::Module,
) -> Result<String, Vec<String>> {
    use crate::verified_ir::{InstructionKind as Inst, Terminator as Term, Type};

    crate::verified_ir::verify(module).map_err(|errors| {
        errors.into_iter().map(|error| format!(
            "backend ASM: IR low-level no verificada en '{}': {}",
            error.function, error.message
        )).collect::<Vec<_>>()
    })?;
    if module.functions.is_empty() {
        return Err(vec!["backend ASM: el módulo low-level no contiene funciones".into()]);
    }

    let mut symbols = HashMap::new();
    let mut used_symbols = HashMap::new();
    for function in &module.functions {
        let asm_symbol = symbol(&function.name);
        if symbols.insert(function.name.clone(), asm_symbol.clone()).is_some()
            || used_symbols.insert(asm_symbol.clone(), function.name.clone()).is_some()
        {
            return Err(vec![format!("backend ASM: colisión de símbolo para '{}'", function.name)]);
        }
        if function.params.len() > ARG_REGS.len()
            || function.params.iter().any(|parameter| parameter.mode != crate::verified_ir::ParamMode::Read)
        {
            return Err(vec![format!("backend ASM: parámetros fuera del ABI scalar read en '{}'", function.name)]);
        }
        if !matches!(function.return_type, Type::Unit | Type::I64 | Type::Bool)
            || function.locals.iter().any(|local| !matches!(local.ty, Type::I64 | Type::Bool))
        {
            return Err(vec![format!("backend ASM: tipos fuera del subset Int/Bool/Unit en '{}'", function.name)]);
        }
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }
    let main = module.functions.iter().find(|function| function.name == "main").unwrap();
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec!["backend ASM: main debe recibir cero parámetros y retornar Unit o Int".into()]);
    }

    let mut output = String::from(
        ".section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_bool:\n    .string \"%d\\n\"\n.text\n"
    );
    let mut needs_overflow_trap = false;

    for (function_index, function) in module.functions.iter().enumerate() {
        let asm_name = &symbols[&function.name];
        let local_count = function.locals.len();
        let value_types = function.blocks.iter()
            .flat_map(|block| block.instructions.iter())
            .filter_map(|instruction| instruction.result.as_ref())
            .map(|result| (result.id, result.ty.clone()))
            .collect::<std::collections::BTreeMap<_, _>>();
        let value_count = value_types.keys().map(|id| id.0 as usize + 1).max().unwrap_or(0);
        let slot_count = local_count.checked_add(value_count)
            .ok_or_else(|| vec![format!("backend ASM: frame size overflow en '{}'", function.name)])?;
        let frame_bytes = slot_count.saturating_mul(8).div_ceil(16) * 16;
        let local_offset = |local: crate::verified_ir::LocalId| offset(local.0 as usize);
        let value_offset = |value: crate::verified_ir::ValueId| offset(local_count + value.0 as usize);
        let block_label = |block: u32| format!(".Lvega_{}_block_{}", function_index, block);
        let return_label = format!(".Lvega_{}_return", function_index);

        let mut body = String::new();
        let mut emit = |text: &str| {
            body.push_str(text);
            body.push('\n');
        };

        emit("    pushq %rbp");
        emit("    movq %rsp, %rbp");
        if frame_bytes != 0 {
            let mut allocation = String::from("    subq $");
            allocation.push_str(&frame_bytes.to_string());
            allocation.push_str(", %rsp");
            emit(&allocation);
        }
        for (index, parameter) in function.params.iter().enumerate() {
            emit(&format!(
                "    movq {}, {}(%rbp)",
                ARG_REGS[index],
                local_offset(parameter.local)
            ));
        }
        emit(&format!("    jmp {}", block_label(function.entry.0)));

        for block in &function.blocks {
            emit(&format!("{}:", block_label(block.id.0)));
            for instruction in &block.instructions {
                match &instruction.kind {
                    Inst::Const { value } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!("backend ASM: Const sin resultado en '{}'", function.name)]
                        })?;
                        match value {
                            crate::verified_ir::Constant::I64(value) => {
                                let mut assembly = String::from("    movabsq $");
                                assembly.push_str(&value.to_string());
                                assembly.push_str(", %rax");
                                emit(&assembly);
                            }
                            crate::verified_ir::Constant::Bool(value) => {
                                let mut assembly = String::from("    movq $");
                                assembly.push_str(&i32::from(*value).to_string());
                                assembly.push_str(", %rax");
                                emit(&assembly);
                            }
                            crate::verified_ir::Constant::F64Bits(_) => {
                                return Err(vec![format!("backend ASM: Float aún no soportado en '{}'", function.name)]);
                            }
                        }
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::LoadCopy { local } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!("backend ASM: LoadCopy sin resultado en '{}'", function.name)]
                        })?;
                        emit(&format!("    movq {}(%rbp), %rax", local_offset(*local)));
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::Store { local, value } => {
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*value)));
                        emit(&format!("    movq %rax, {}(%rbp)", local_offset(*local)));
                    }
                    Inst::Unary { op, operand, integer_overflow } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!("backend ASM: Unary sin resultado en '{}'", function.name)]
                        })?;
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*operand)));
                        match op {
                            crate::verified_ir::UnaryOp::Not => {
                                emit("    testq %rax, %rax");
                                emit("    sete %al");
                                emit("    movzbq %al, %rax");
                            }
                            crate::verified_ir::UnaryOp::Negate => {
                                if *integer_overflow != Some(crate::verified_ir::OverflowMode::Checked) {
                                    return Err(vec![format!("backend ASM: negación Int sin política checked en '{}'", function.name)]);
                                }
                                emit("    negq %rax");
                                emit("    jo .Lvega_overflow");
                                needs_overflow_trap = true;
                            }
                        }
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::Binary { op, left, right, semantics } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![format!("backend ASM: Binary sin resultado en '{}'", function.name)]
                        })?;
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*left)));
                        emit("    pushq %rax");
                        emit(&format!("    movq {}(%rbp), %rcx", value_offset(*right)));
                        emit("    popq %rax");
                        match op {
                            crate::verified_ir::BinaryOp::Add
                            | crate::verified_ir::BinaryOp::Subtract
                            | crate::verified_ir::BinaryOp::Multiply => {
                                if !matches!(semantics, crate::verified_ir::BinarySemantics::Integer {
                                    overflow: crate::verified_ir::OverflowMode::Checked
                                }) {
                                    return Err(vec![format!("backend ASM: aritmética Int sin overflow checked en '{}'", function.name)]);
                                }
                                match op {
                                    crate::verified_ir::BinaryOp::Add => emit("    addq %rcx, %rax"),
                                    crate::verified_ir::BinaryOp::Subtract => emit("    subq %rcx, %rax"),
                                    crate::verified_ir::BinaryOp::Multiply => emit("    imulq %rcx, %rax"),
                                    _ => unreachable!(),
                                }
                                emit("    jo .Lvega_overflow");
                                needs_overflow_trap = true;
                            }
                            crate::verified_ir::BinaryOp::Equal
                            | crate::verified_ir::BinaryOp::NotEqual
                            | crate::verified_ir::BinaryOp::Less
                            | crate::verified_ir::BinaryOp::LessEqual
                            | crate::verified_ir::BinaryOp::Greater
                            | crate::verified_ir::BinaryOp::GreaterEqual => {
                                emit("    cmpq %rcx, %rax");
                                let set_instruction = match op {
                                    crate::verified_ir::BinaryOp::Equal => "sete",
                                    crate::verified_ir::BinaryOp::NotEqual => "setne",
                                    crate::verified_ir::BinaryOp::Less => "setl",
                                    crate::verified_ir::BinaryOp::LessEqual => "setle",
                                    crate::verified_ir::BinaryOp::Greater => "setg",
                                    crate::verified_ir::BinaryOp::GreaterEqual => "setge",
                                    _ => unreachable!(),
                                };
                                emit(&format!("    {} %al", set_instruction));
                                emit("    movzbq %al, %rax");
                            }
                            crate::verified_ir::BinaryOp::And | crate::verified_ir::BinaryOp::Or => {
                                return Err(vec!["backend ASM: And/Or requiere short-circuit bajado a CFG".into()]);
                            }
                        }
                        emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                    }
                    Inst::Call { callee, args } => {
                        let target = symbols.get(callee).ok_or_else(|| {
                            vec![format!("backend ASM: llamada a símbolo no definido '{}'", callee)]
                        })?;
                        let callee_function = module.functions.iter()
                            .find(|candidate| candidate.name == *callee)
                            .ok_or_else(|| vec![format!("backend ASM: firma ausente para '{}'", callee)])?;
                        if args.len() != callee_function.params.len() || args.len() > ARG_REGS.len() {
                            return Err(vec![format!("backend ASM: aridad incompatible en llamada a '{}'", callee)]);
                        }
                        for (index, argument) in args.iter().enumerate() {
                            emit(&format!(
                                "    movq {}(%rbp), {}",
                                value_offset(*argument),
                                ARG_REGS[index]
                            ));
                        }
                        emit(&format!("    call {}", target));
                        if let Some(result) = &instruction.result {
                            emit(&format!("    movq %rax, {}(%rbp)", value_offset(result.id)));
                        }
                    }
                    Inst::Print { value } => {
                        let value_type = value_types.get(value).ok_or_else(|| {
                            vec![format!("backend ASM: tipo de Print ausente para ValueId {}", value.0)]
                        })?;
                        let format_label = match value_type {
                            Type::I64 => ".Lvega_fmt_int",
                            Type::Bool => ".Lvega_fmt_bool",
                            _ => return Err(vec!["backend ASM: Print solo admite Int/Bool".into()]),
                        };
                        emit(&format!("    movq {}(%rbp), %rsi", value_offset(*value)));
                        emit(&format!("    leaq {}(%rip), %rdi", format_label));
                        emit("    xorl %eax, %eax");
                        emit("    call printf@PLT");
                        emit("    xorl %eax, %eax");
                    }
                    Inst::MoveOut { .. }
                    | Inst::Borrow { .. }
                    | Inst::EndBorrow { .. }
                    | Inst::Drop { .. } => {
                        return Err(vec![format!(
                            "backend ASM: instrucción de ownership {:?} fuera del subset scalar",
                            instruction.kind
                        )]);
                    }
                }
            }

            match &block.terminator {
                Term::Jump(target) => emit(&format!("    jmp {}", block_label(target.0))),
                Term::Branch { condition, then_block, else_block } => {
                    emit(&format!("    movq {}(%rbp), %rax", value_offset(*condition)));
                    emit("    testq %rax, %rax");
                    emit(&format!("    jne {}", block_label(then_block.0)));
                    emit(&format!("    jmp {}", block_label(else_block.0)));
                }
                Term::Return(value) => {
                    if let Some(value) = value {
                        emit(&format!("    movq {}(%rbp), %rax", value_offset(*value)));
                    } else {
                        emit("    xorl %eax, %eax");
                    }
                    emit(&format!("    jmp {}", return_label));
                }
                Term::Unreachable => emit("    ud2"),
            }
        }

        emit(&format!("{}:", return_label));
        emit("    leave");
        emit("    ret");
        drop(emit);
        output.push_str(&format!(
            "\n.globl {}\n.type {}, @function\n{}:\n",
            asm_name, asm_name, asm_name
        ));
        output.push_str(&body);
        output.push_str(&format!(".size {}, .-{}\n", asm_name, asm_name));
    }

    if needs_overflow_trap {
        output.push_str("\n.Lvega_overflow:\n    ud2\n");
    }
    output.push_str("\n.section .note.GNU-stack,\"\",@progbits\n");
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    fn lower_verified_source(source: &str) -> Result<crate::verified_ir::Module, Vec<String>> {
        let tokens = Lexer::new(source)
            .tokenize()
            .map_err(|error| vec![error.to_string()])?;
        let program = Parser::new(tokens)
            .parse_program()
            .map_err(|error| vec![error.to_string()])?;
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        if !type_errors.is_empty() {
            return Err(type_errors.iter().map(ToString::to_string).collect());
        }
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        if !ownership_errors.is_empty() {
            return Err(ownership_errors.into_iter().map(|error| error.msg).collect());
        }
        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .map_err(|errors| errors.into_iter().map(|error| error.message).collect::<Vec<_>>())?;
        crate::verified_ir::verify(&module)
            .map_err(|errors| errors.into_iter().map(|error| error.message).collect::<Vec<_>>())?;
        Ok(module)
    }

    #[test]
    fn emits_from_verified_cfg_operations_and_block_terminators() {
        let source = "fn inc(x: Int) -> Int:\n    return x + 1\n\nfn main() -> Int:\n    var total = 0\n    var i = 0\n    while i < 4:\n        i = i + 1\n        if i == 2:\n            continue\n        total = total + inc(i)\n    print(total)\n    return 0\n";
        let module = lower_verified_source(source).unwrap();
        let frontend = module.frontend.as_ref().expect("frontend module");
        assert!(frontend.functions.iter().any(|function| {
            function.ownership_cfg.blocks.iter().any(|block| {
                block.operations().any(|operation| {
                    matches!(operation, crate::ownership_cfg::OwnershipOperation::AssignLocal { .. })
                })
            })
        }));
        let low_level = crate::verified_ir::lower_scalar_frontend(&module).unwrap();
        assert!(!low_level.functions.is_empty());
        assert!(low_level.functions.iter().any(|function| {
            function.blocks.iter().any(|block| block.instructions.iter().any(|instruction| {
                matches!(instruction.kind, crate::verified_ir::InstructionKind::Print { .. })
            }))
        }));
        let assembly = generate_low_level_verified(&low_level).unwrap();
        assert!(assembly.contains(".globl main"));
        assert!(assembly.contains("addq %rcx, %rax"));
        assert!(assembly.contains("call vega_inc"));
        assert!(assembly.contains("call printf@PLT"));
        assert!(assembly.contains("jne .Lvega_"));
        assert!(assembly.contains(".note.GNU-stack"));
    }

    #[test]
    fn emite_asm_nativo_desde_ir() {
        let source = "fn add(a: Int, b: Int) -> Int:\n    return a + b\n\nfn main() -> Int:\n    print(add(19, 23))\n    return 0\n";
        let program = Parser::new(Lexer::new(source).tokenize().unwrap())
            .parse_program()
            .unwrap();
        let assembly = generate(&program).unwrap();
        assert!(assembly.contains(".globl main"));
        assert!(assembly.contains("addq %rcx, %rax"));
        assert!(assembly.contains("call vega_add"));
        assert!(assembly.contains("call printf@PLT"));
        assert!(assembly.contains(".note.GNU-stack"));
    }

    #[test]
    fn rechaza_strings_sin_tratarles_como_escalars() {
        let source = "fn main():\n    print(\"hola\")\n";
        let program = Parser::new(Lexer::new(source).tokenize().unwrap())
            .parse_program()
            .unwrap();
        assert!(generate(&program)
            .unwrap_err()
            .iter()
            .any(|error| error.contains("String")));
    }
}
