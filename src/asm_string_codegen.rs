use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ownership_cfg::OwnershipTerminator;
use crate::resource_ir::{
    AllocationId, ResourceInstruction, ResourceSsaFunction, ResourceSsaModule,
};
use crate::verified_ir::{
    FrontendAccess, FrontendBinaryOp, FrontendCallable, FrontendExpression, FrontendExpressionKind,
    FrontendFunction, LayoutType, LocalId, Module, ParamMode, Type, ValueId,
};

const STRING_WORDS: usize = 7;
const STRING_PTR: usize = 0;
const STRING_LEN: usize = 1;
const STRING_HEAP: usize = 2;
const STRING_OWNER_FUNCTION: usize = 3;
const STRING_OWNER_INDEX: usize = 4;
const STRING_OWNER_KIND: usize = 5;
const STRING_ACTIVE: usize = 6;

#[derive(Clone)]
struct Literal {
    label: String,
    bytes: Vec<u8>,
}

#[derive(Clone)]
struct Frame {
    locals: Vec<isize>,
    values: Vec<isize>,
    string_return_pointer: Option<isize>,
    frame_bytes: usize,
}

impl Frame {
    fn new(function: &FrontendFunction) -> Result<Self, String> {
        let mut next_slot = 0usize;
        let mut allocate = |width: usize| -> Result<isize, String> {
            next_slot = next_slot
                .checked_add(width)
                .ok_or_else(|| "tamaño de frame fuera de rango".to_string())?;
            isize::try_from(next_slot)
                .ok()
                .and_then(|slot| slot.checked_mul(-8))
                .ok_or_else(|| "offset de frame fuera de rango".to_string())
        };
        let mut locals = Vec::with_capacity(function.locals.len());
        for local in &function.locals {
            let width = if local.ty == Type::String {
                if local.parameter == Some(ParamMode::Read) {
                    2
                } else {
                    STRING_WORDS
                }
            } else {
                1
            };
            locals.push(allocate(width)?);
        }
        let mut values = Vec::with_capacity(function.expressions.len());
        for expression in &function.expressions {
            let width = if expression.ty == Type::String {
                STRING_WORDS
            } else {
                1
            };
            values.push(allocate(width)?);
        }
        let string_return_pointer = if function.return_type == Type::String {
            Some(allocate(1)?)
        } else {
            None
        };
        let bytes = next_slot
            .checked_mul(8)
            .ok_or_else(|| "tamaño de frame fuera de rango".to_string())?;
        let frame_bytes = bytes.div_ceil(16) * 16;
        Ok(Self {
            locals,
            values,
            string_return_pointer,
            frame_bytes,
        })
    }

    fn local(&self, local: LocalId) -> Result<isize, String> {
        self.locals
            .get(local.0 as usize)
            .copied()
            .ok_or_else(|| format!("LocalId {} fuera del frame", local.0))
    }

    fn value(&self, value: ValueId) -> Result<isize, String> {
        self.values
            .get(value.0 as usize)
            .copied()
            .ok_or_else(|| format!("ValueId {} fuera del frame", value.0))
    }
}

fn field(base: isize, index: usize) -> String {
    format!("{}(%rbp)", base + 8 * index as isize)
}

fn fail(function: &FrontendFunction, message: impl Into<String>) -> String {
    format!("backend ASM String: {}: {}", function.name, message.into())
}

fn owner_kind(kind: crate::owner_model::OwnerIdentityKind) -> u32 {
    match kind {
        crate::owner_model::OwnerIdentityKind::Parameter => 0,
        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
        crate::owner_model::OwnerIdentityKind::Projection => 2,
        crate::owner_model::OwnerIdentityKind::Phi => 3,
        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
    }
}

pub(crate) fn generate(
    module: &Module,
    resources: &ResourceSsaModule,
    drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Result<String, Vec<String>> {
    let frontend = module
        .frontend
        .as_ref()
        .ok_or_else(|| vec!["backend ASM requiere la IR frontend verificada".into()])?;
    if !frontend.declarations.is_empty() || !frontend.borrow_contracts.is_empty() {
        return Err(vec![
            "backend ASM String no admite declaraciones, FFI ni retornos prestados".into(),
        ]);
    }
    if resources.functions.len() != frontend.functions.len() {
        return Err(vec![
            "backend ASM String recibió módulos frontend y Resource SSA incompatibles".into(),
        ]);
    }
    if drop_plans
        .keys()
        .any(|layout| *layout != LayoutType::String)
        || drop_plans
            .values()
            .any(|plan| plan.root != LayoutType::String)
    {
        return Err(vec![
            "backend ASM String no tiene Drop glue para tipos distintos de String".into(),
        ]);
    }

    let mut symbols = HashMap::new();
    let mut used_symbols = BTreeSet::new();
    let mut literals = HashMap::<AllocationId, Literal>::new();
    let mut contains_string = false;
    for (index, function) in frontend.functions.iter().enumerate() {
        if function.name != resources.functions[index].name {
            return Err(vec![fail(
                function,
                "el orden de funciones difiere entre frontend y Resource SSA",
            )]);
        }
        let assembly_symbol = crate::asm_codegen::symbol(&function.name);
        if symbols
            .insert(function.name.clone(), assembly_symbol.clone())
            .is_some()
            || !used_symbols.insert(assembly_symbol)
        {
            return Err(vec![fail(function, "colisión de símbolo")]);
        }
        if !function.generic_params.is_empty()
            || !function.generic_bounds.is_empty()
            || function.is_async
            || !function.attributes.is_empty()
            || function.return_origin.is_some()
            || !matches!(
                function.return_type,
                Type::Unit | Type::Bool | Type::I64 | Type::String
            )
        {
            return Err(vec![fail(
                function,
                "firma, atributos o ejecución async sin lowering String nativo",
            )]);
        }
        for local in &function.locals {
            if !matches!(local.ty, Type::Unit | Type::Bool | Type::I64 | Type::String) {
                return Err(vec![fail(
                    function,
                    format!("tipo local no soportado: {:?}", local.ty),
                )]);
            }
            if local.parameter == Some(ParamMode::Mut) {
                return Err(vec![fail(
                    function,
                    "parámetros mut no tienen ABI String nativo",
                )]);
            }
            contains_string |= local.ty == Type::String;
        }
        contains_string |= function.return_type == Type::String;
        contains_string |= function
            .expressions
            .iter()
            .any(|expression| expression.ty == Type::String);
        if resources.functions[index]
            .owner_model
            .definitions
            .iter()
            .any(|definition| definition.ty != Type::String)
        {
            return Err(vec![fail(
                function,
                "Resource SSA contiene propietarios sin representación ASM",
            )]);
        }
        for block in &resources.functions[index].blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::AllocateString {
                    allocation, bytes, ..
                } = instruction
                {
                    let label = format!(".Lvega_string_{}", allocation.0);
                    if literals
                        .insert(
                            *allocation,
                            Literal {
                                label,
                                bytes: bytes.clone(),
                            },
                        )
                        .is_some()
                    {
                        return Err(vec![fail(function, "AllocationId String duplicado")]);
                    }
                }
            }
        }
    }
    if !contains_string {
        return Err(vec![
            "backend ASM String se invocó sin valores String en el frontend".into(),
        ]);
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }
    let main = frontend
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("symbol table contains main");
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec![
            "backend ASM: main debe recibir cero parámetros y retornar Unit o Int".into(),
        ]);
    }

    let mut output = String::from(
        ".section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_true:\n    .string \"true\"\n.Lvega_false:\n    .string \"false\"\n.Lvega_alloc_error:\n    .ascii \"panic: fallo al concatenar String\\n\"\n.Lvega_overflow_error:\n    .ascii \"panic: String demasiado grande para concatenar\\n\"\n.Lvega_owner_error:\n    .ascii \"panic: estado de String propietario invalido\\n\"\n",
    );
    for literal in literals.values() {
        output.push_str(&format!("{}:\n", literal.label));
        if literal.bytes.is_empty() {
            output.push_str("    .byte 0\n");
        } else {
            for chunk in literal.bytes.chunks(16) {
                output.push_str("    .byte ");
                for (index, byte) in chunk.iter().enumerate() {
                    if index > 0 {
                        output.push_str(", ");
                    }
                    output.push_str(&format!("{byte}"));
                }
                output.push('\n');
            }
            output.push_str("    .byte 0\n");
        }
    }
    output.push_str(".text\n");

    for (index, (function, resources)) in frontend
        .functions
        .iter()
        .zip(&resources.functions)
        .enumerate()
    {
        let mut emitter =
            FunctionEmitter::new(function, resources, frontend, &symbols, &literals, index)
                .map_err(|error| vec![error])?;
        output.push_str(&emitter.emit().map_err(|error| vec![error])?);
    }
    output.push_str(
        r#"
.Lvega_string_alloc_failure:
    movq $2, %rdi
    leaq .Lvega_alloc_error(%rip), %rsi
    movq $34, %rdx
    jmp .Lvega_string_exit
.Lvega_string_overflow:
    movq $2, %rdi
    leaq .Lvega_overflow_error(%rip), %rsi
    movq $47, %rdx
    jmp .Lvega_string_exit
.Lvega_string_invalid_owner:
    movq $2, %rdi
    leaq .Lvega_owner_error(%rip), %rsi
    movq $44, %rdx
.Lvega_string_exit:
    call write@PLT
    movq $101, %rdi
    call exit@PLT
.Lvega_integer_overflow:
    ud2
.section .note.GNU-stack,"",@progbits
"#,
    );
    Ok(output)
}

struct FunctionEmitter<'a> {
    function: &'a FrontendFunction,
    resources: &'a ResourceSsaFunction,
    module: &'a crate::verified_ir::FrontendModule,
    symbols: &'a HashMap<String, String>,
    literals: &'a HashMap<AllocationId, Literal>,
    value_slots: HashMap<ValueId, LocalId>,
    frame: Frame,
    function_index: usize,
    emitted: BTreeSet<ValueId>,
    allocated_literals: BTreeSet<ValueId>,
    body: String,
    next_label: usize,
}

impl<'a> FunctionEmitter<'a> {
    fn new(
        function: &'a FrontendFunction,
        resources: &'a ResourceSsaFunction,
        module: &'a crate::verified_ir::FrontendModule,
        symbols: &'a HashMap<String, String>,
        literals: &'a HashMap<AllocationId, Literal>,
        function_index: usize,
    ) -> Result<Self, String> {
        if function.ownership_cfg.blocks.is_empty() {
            return Err(fail(function, "falta CFG de ownership"));
        }
        let mut value_slots = resources
            .owner_model
            .temporary_values
            .iter()
            .copied()
            .collect::<HashMap<_, _>>();
        for block in &resources.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::AllocateString {
                    value,
                    owner_slot: Some(local),
                    ..
                } = instruction
                {
                    value_slots.insert(*value, *local);
                }
            }
        }
        Ok(Self {
            function,
            resources,
            module,
            symbols,
            literals,
            value_slots,
            frame: Frame::new(function).map_err(|error| fail(function, error))?,
            function_index,
            emitted: BTreeSet::new(),
            allocated_literals: BTreeSet::new(),
            body: String::new(),
            next_label: 0,
        })
    }

    fn line(&mut self, value: impl AsRef<str>) {
        self.body.push_str("    ");
        self.body.push_str(value.as_ref());
        self.body.push('\n');
    }

    fn label(&mut self, value: impl AsRef<str>) {
        self.body.push_str(value.as_ref());
        self.body.push_str(":\n");
    }

    fn fresh_label(&mut self, suffix: &str) -> String {
        let label = format!(
            ".Lvega_{}_{}_{}",
            self.function_index, suffix, self.next_label
        );
        self.next_label += 1;
        label
    }

    fn expression(&self, id: ValueId) -> Result<&FrontendExpression, String> {
        self.function
            .expressions
            .get(id.0 as usize)
            .filter(|expression| expression.id == id)
            .ok_or_else(|| fail(self.function, format!("ValueId {} inexistente", id.0)))
    }

    fn local_type(&self, id: LocalId) -> Result<&crate::verified_ir::FrontendLocal, String> {
        self.function
            .locals
            .get(id.0 as usize)
            .filter(|local| local.id == id)
            .ok_or_else(|| fail(self.function, format!("LocalId {} inexistente", id.0)))
    }

    fn value_storage(&self, id: ValueId) -> Result<isize, String> {
        if let Some(local) = self.value_slots.get(&id) {
            return self.frame.local(*local);
        }
        self.frame.value(id)
    }

    fn block_label(&self, id: u32) -> String {
        format!(".Lvega_{}_block_{}", self.function_index, id)
    }

    fn emit(&mut self) -> Result<String, String> {
        self.emit_prologue()?;
        self.line(format!("jmp {}", self.block_label(self.resources.entry)));
        for block_index in 0..self.resources.blocks.len() {
            let block = self.resources.blocks[block_index].clone();
            self.label(self.block_label(block.id));
            let mut pending_moves = BTreeSet::new();
            for (instruction_index, instruction) in block.instructions.iter().enumerate() {
                self.emit_instruction(
                    instruction,
                    &block.terminator,
                    &mut pending_moves,
                    block.id,
                    instruction_index,
                )?;
            }
            self.emit_terminator(&block.terminator, &mut pending_moves)?;
        }
        let return_label = format!(".Lvega_{}_return", self.function_index);
        self.label(return_label);
        self.line("leave");
        self.line("ret");
        let name = self.symbols[&self.function.name].clone();
        Ok(format!(
            "\n.globl {name}\n.type {name}, @function\n{name}:\n{} .size {name}, .-{name}\n",
            self.body
        ))
    }

    fn emit_prologue(&mut self) -> Result<(), String> {
        self.line("pushq %rbp");
        self.line("movq %rsp, %rbp");
        if self.frame.frame_bytes > 0 {
            self.line(format!("subq ${}, %rsp", self.frame.frame_bytes));
        }
        for (index, local) in self.function.locals.iter().enumerate() {
            if local.ty == Type::String {
                let width = if local.parameter == Some(ParamMode::Read) {
                    2
                } else {
                    STRING_WORDS
                };
                let base = self.frame.locals[index];
                for field_index in 0..width {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            }
        }
        for expression in &self.function.expressions {
            if expression.ty == Type::String {
                let base = self.frame.value(expression.id)?;
                for field_index in 0..STRING_WORDS {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            }
        }
        let mut register = 0usize;
        if self.function.return_type == Type::String {
            let return_slot = self
                .frame
                .string_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno String"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        }
        for parameter in &self.function.params {
            let local = self.local_type(parameter.local)?;
            let base = self.frame.local(parameter.local)?;
            if local.ty == Type::String {
                match parameter.mode {
                    ParamMode::Read => {
                        if register + 1 >= 6 {
                            return Err(fail(self.function, "ABI String excede seis registros"));
                        }
                        self.line(format!(
                            "movq {}, {}",
                            crate::asm_codegen::ARG_REGS[register],
                            field(base, STRING_PTR)
                        ));
                        self.line(format!(
                            "movq {}, {}",
                            crate::asm_codegen::ARG_REGS[register + 1],
                            field(base, STRING_LEN)
                        ));
                        register += 2;
                    }
                    ParamMode::Own => {
                        if register >= 6 {
                            return Err(fail(self.function, "ABI String excede seis registros"));
                        }
                        self.move_from_pointer(crate::asm_codegen::ARG_REGS[register], base, true);
                        register += 1;
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro String mut no soportado"))
                    }
                }
            } else {
                if register >= 6 {
                    return Err(fail(self.function, "ABI scalar excede seis registros"));
                }
                self.line(format!(
                    "movq {}, {}",
                    crate::asm_codegen::ARG_REGS[register],
                    field(base, 0)
                ));
                register += 1;
            }
        }
        Ok(())
    }

    fn move_from_pointer(&mut self, source_register: &str, destination: isize, check: bool) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        if check {
            self.line(format!("cmpq $1, {}(%r10)", STRING_ACTIVE * 8));
            self.line("jne .Lvega_string_invalid_owner");
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn move_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn emit_drop(&mut self, base: isize, block: u32, instruction: usize, conditional: bool) {
        let done = format!(
            ".Lvega_{}_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let active = format!(
            ".Lvega_{}_drop_{}_{}_active",
            self.function_index, block, instruction
        );
        let skip_free = format!(
            ".Lvega_{}_drop_{}_{}_clear",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $1, {}", field(base, STRING_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("cmpq $0, {}", field(base, STRING_HEAP)));
        self.line(format!("je {skip_free}"));
        self.line(format!("cmpq $1, {}", field(base, STRING_HEAP)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %rdi", field(base, STRING_PTR)));
        self.line("testq %rdi, %rdi");
        self.line("je .Lvega_string_invalid_owner");
        self.line("call free@PLT");
        self.label(skip_free);
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
    }

    fn returns_from_local(&self, value: ValueId, local: LocalId) -> bool {
        if self.value_slots.get(&value) == Some(&local) {
            return true;
        }
        self.expression(value).is_ok_and(|expression| {
            matches!(expression.kind, FrontendExpressionKind::Local(source) if source == local)
        })
    }

    fn emit_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
        block: u32,
        instruction_index: usize,
    ) -> Result<(), String> {
        match instruction {
            ResourceInstruction::AllocateString {
                allocation,
                value,
                owner_slot,
                owner,
                byte_len,
                ..
            } => {
                let literal = self
                    .literals
                    .get(allocation)
                    .ok_or_else(|| fail(self.function, "literal String sin datos"))?;
                let destination = if let Some(local) = owner_slot {
                    self.frame.local(*local)?
                } else {
                    self.value_storage(*value)?
                };
                self.line(format!("leaq {}(%rip), %rax", literal.label));
                self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
                self.line(format!(
                    "movq ${}, {}",
                    byte_len,
                    field(destination, STRING_LEN)
                ));
                self.line(format!("movq $0, {}", field(destination, STRING_HEAP)));
                self.line(format!(
                    "movq ${}, {}",
                    owner.function,
                    field(destination, STRING_OWNER_FUNCTION)
                ));
                self.line(format!(
                    "movq ${}, {}",
                    owner.index,
                    field(destination, STRING_OWNER_INDEX)
                ));
                self.line(format!(
                    "movq ${}, {}",
                    owner_kind(owner.kind),
                    field(destination, STRING_OWNER_KIND)
                ));
                self.line(format!("movq $1, {}", field(destination, STRING_ACTIVE)));
                self.allocated_literals.insert(*value);
            }
            ResourceInstruction::MoveOwner { place } => {
                if !place.projections.is_empty() || self.local_type(place.local)?.ty != Type::String
                {
                    return Err(fail(
                        self.function,
                        "MoveOwner ASM solo admite slots String raíz",
                    ));
                }
                if self.local_type(place.local)?.parameter == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                pending_moves.insert(place.local);
            }
            ResourceInstruction::DropOwner {
                place,
                ty,
                conditional,
            } => {
                if *ty != Type::String || !place.projections.is_empty() {
                    return Err(fail(
                        self.function,
                        "DropOwner ASM solo admite slots String raíz",
                    ));
                }
                if matches!(terminator, OwnershipTerminator::Return(Some(value)) if self.returns_from_local(*value, place.local))
                {
                    return Ok(());
                }
                self.emit_drop(
                    self.frame.local(place.local)?,
                    block,
                    instruction_index,
                    *conditional,
                );
            }
            ResourceInstruction::AssignOwner {
                local,
                value,
                replaces_owner,
            } => {
                if self.local_type(*local)?.ty != Type::String
                    || self.local_type(*local)?.parameter == Some(ParamMode::Read)
                    || self.expression(*value)?.ty != Type::String
                {
                    return Err(fail(
                        self.function,
                        "AssignOwner no String o destino no propio",
                    ));
                }
                self.emit_owned_expression(*value, pending_moves)?;
                let destination = self.frame.local(*local)?;
                if *replaces_owner {
                    self.emit_drop(destination, block, instruction_index, true);
                } else {
                    self.line(format!("cmpq $0, {}", field(destination, STRING_ACTIVE)));
                    self.line("jne .Lvega_string_invalid_owner");
                }
                let source = self.value_storage(*value)?;
                self.move_record(source, destination);
            }
            ResourceInstruction::AssignLocal { local, value } => {
                let local_info = self.local_type(*local)?;
                if !matches!(local_info.ty, Type::I64 | Type::Bool)
                    || self.expression(*value)?.ty != local_info.ty
                {
                    return Err(fail(self.function, "AssignLocal solo admite Int y Bool"));
                }
                self.emit_expression(*value, pending_moves)?;
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(*value)?, 0)
                ));
                self.line(format!(
                    "movq %rax, {}",
                    field(self.frame.local(*local)?, 0)
                ));
            }
            ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                self.emit_expression(*call, pending_moves)?;
            }
            ResourceInstruction::InitializeOwner { .. }
            | ResourceInstruction::ReadOwner { .. }
            | ResourceInstruction::BorrowOwner { .. }
            | ResourceInstruction::EndBorrow { .. } => {}
            other => {
                return Err(fail(
                    self.function,
                    format!("instrucción Resource SSA sin lowering ASM String: {other:?}"),
                ))
            }
        }
        Ok(())
    }

    fn emit_expression(
        &mut self,
        id: ValueId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        if !self.emitted.insert(id) {
            return Ok(());
        }
        let expression = self.expression(id)?.clone();
        let destination = self.value_storage(id)?;
        match expression.kind {
            FrontendExpressionKind::String(_) => {
                if !self.allocated_literals.contains(&id) {
                    return Err(fail(
                        self.function,
                        format!("String ValueId {} carece de AllocateString", id.0),
                    ));
                }
            }
            FrontendExpressionKind::F64Bits(_) => {
                return Err(fail(self.function, "Float no tiene lowering ASM String"));
            }
            FrontendExpressionKind::Bool(value) => {
                self.line(format!("movq ${}, %rax", i32::from(value)));
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            FrontendExpressionKind::I64(value) => {
                self.line(format!("movabsq ${value}, %rax"));
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            FrontendExpressionKind::Local(local) => {
                let source = self.frame.local(local)?;
                match expression.ty {
                    Type::String => {
                        self.line(format!("movq {}, %rax", field(source, STRING_PTR)));
                        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
                        self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
                        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
                    }
                    Type::I64 | Type::Bool => {
                        self.line(format!("movq {}, %rax", field(source, 0)));
                        self.line(format!("movq %rax, {}", field(destination, 0)));
                    }
                    _ => return Err(fail(self.function, "lectura local no soportada")),
                }
            }
            FrontendExpressionKind::Unary { op, operand } => {
                self.emit_expression(operand, pending_moves)?;
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(operand)?, 0)
                ));
                match op {
                    crate::verified_ir::UnaryOp::Not => {
                        self.line("testq %rax, %rax");
                        self.line("sete %al");
                        self.line("movzbq %al, %rax");
                    }
                    crate::verified_ir::UnaryOp::Negate => {
                        self.line("negq %rax");
                        self.line("jo .Lvega_integer_overflow");
                    }
                }
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            FrontendExpressionKind::Binary { op, left, right } => {
                let left_type = self.expression(left)?.ty.clone();
                let right_type = self.expression(right)?.ty.clone();
                if expression.ty == Type::String
                    && left_type == Type::String
                    && right_type == Type::String
                    && op == FrontendBinaryOp::Add
                {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_concat(id, left, right, destination)?;
                } else if left_type == Type::String
                    && right_type == Type::String
                    && matches!(op, FrontendBinaryOp::Eq | FrontendBinaryOp::Ne)
                {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_string_comparison(op, left, right, destination)?;
                } else if matches!(op, FrontendBinaryOp::And | FrontendBinaryOp::Or) {
                    self.emit_boolean_binary(op, left, right, destination, pending_moves)?;
                } else {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_scalar_binary(op, left, right, destination)?;
                }
            }
            FrontendExpressionKind::Call {
                callee, arguments, ..
            } => self.emit_call(id, callee, &arguments, pending_moves)?,
            FrontendExpressionKind::Symbol(_)
            | FrontendExpressionKind::Field { .. }
            | FrontendExpressionKind::Index { .. }
            | FrontendExpressionKind::Try(_)
            | FrontendExpressionKind::Await(_)
            | FrontendExpressionKind::Lambda { .. }
            | FrontendExpressionKind::List(_)
            | FrontendExpressionKind::Map(_) => {
                return Err(fail(
                    self.function,
                    format!("expresión ASM String no soportada: {:?}", expression.kind),
                ))
            }
        }
        Ok(())
    }

    fn emit_owned_expression(
        &mut self,
        id: ValueId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let expression = self.expression(id)?.clone();
        if expression.ty != Type::String {
            return self.emit_expression(id, pending_moves);
        }
        if let FrontendExpressionKind::Local(local) = expression.kind {
            let local_info = self.local_type(local)?;
            if local_info.parameter == Some(ParamMode::Read) {
                return Err(fail(self.function, "no se puede mover un parámetro read"));
            }
            let source = self.frame.local(local)?;
            let destination = self.value_storage(id)?;
            self.move_record(source, destination);
            pending_moves.remove(&local);
            self.emitted.insert(id);
            return Ok(());
        }
        self.emit_expression(id, pending_moves)
    }

    fn emit_concat(
        &mut self,
        value: ValueId,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let owner = self
            .resources
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| fail(self.function, "concatenación sin OwnerId verificado"))?;
        let left_slot = self.value_storage(left)?;
        let right_slot = self.value_storage(right)?;
        self.line(format!("movq {}, %rax", field(left_slot, STRING_LEN)));
        self.line(format!("addq {}, %rax", field(right_slot, STRING_LEN)));
        self.line("jo .Lvega_integer_overflow");
        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
        self.line("addq $1, %rax");
        self.line("jo .Lvega_string_overflow");
        self.line("movq %rax, %rdi");
        self.line("call malloc@PLT");
        self.line("testq %rax, %rax");
        self.line("je .Lvega_string_alloc_failure");
        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
        self.line(format!("movq $1, {}", field(destination, STRING_HEAP)));
        self.line(format!(
            "movq ${}, {}",
            owner.function,
            field(destination, STRING_OWNER_FUNCTION)
        ));
        self.line(format!(
            "movq ${}, {}",
            owner.index,
            field(destination, STRING_OWNER_INDEX)
        ));
        self.line(format!(
            "movq ${}, {}",
            owner_kind(owner.kind),
            field(destination, STRING_OWNER_KIND)
        ));
        let left_done = self.fresh_label("concat_left_done");
        self.line(format!("cmpq $0, {}", field(left_slot, STRING_LEN)));
        self.line(format!("je {left_done}"));
        self.line(format!("movq {}, %rdi", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rsi", field(left_slot, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(left_slot, STRING_LEN)));
        self.line("call memcpy@PLT");
        self.label(left_done);
        let right_done = self.fresh_label("concat_right_done");
        self.line(format!("cmpq $0, {}", field(right_slot, STRING_LEN)));
        self.line(format!("je {right_done}"));
        self.line(format!("movq {}, %rdi", field(destination, STRING_PTR)));
        self.line(format!("addq {}, %rdi", field(left_slot, STRING_LEN)));
        self.line(format!("movq {}, %rsi", field(right_slot, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(right_slot, STRING_LEN)));
        self.line("call memcpy@PLT");
        self.label(right_done);
        self.line(format!("movq {}, %rax", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rcx", field(destination, STRING_LEN)));
        self.line("movb $0, (%rax,%rcx)");
        self.line(format!("movq $1, {}", field(destination, STRING_ACTIVE)));
        Ok(())
    }

    fn emit_string_comparison(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let left = self.value_storage(left)?;
        let right = self.value_storage(right)?;
        let not_equal = self.fresh_label("string_not_equal");
        let done = self.fresh_label("string_compare_done");
        self.line(format!("movq {}, %rax", field(left, STRING_LEN)));
        self.line(format!("cmpq {}, %rax", field(right, STRING_LEN)));
        self.line(format!("jne {not_equal}"));
        self.line("testq %rax, %rax");
        self.line(format!("je {done}"));
        self.line(format!("movq {}, %rdi", field(left, STRING_PTR)));
        self.line(format!("movq {}, %rsi", field(right, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(left, STRING_LEN)));
        self.line("call memcmp@PLT");
        self.line("testl %eax, %eax");
        self.line(format!("je {done}"));
        self.label(not_equal);
        self.line("movq $0, %rax");
        let equal_done = self.fresh_label("string_compare_value");
        self.line(format!("jmp {equal_done}"));
        self.label(done);
        self.line("movq $1, %rax");
        self.label(equal_done);
        if op == FrontendBinaryOp::Ne {
            self.line("xorq $1, %rax");
        }
        self.line(format!("movq %rax, {}", field(destination, 0)));
        Ok(())
    }

    fn emit_boolean_binary(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        self.emit_expression(left, pending_moves)?;
        let short = self.fresh_label("boolean_short");
        let done = self.fresh_label("boolean_done");
        self.line(format!(
            "movq {}, %rax",
            field(self.value_storage(left)?, 0)
        ));
        self.line("testq %rax, %rax");
        match op {
            FrontendBinaryOp::And => self.line(format!("je {short}")),
            FrontendBinaryOp::Or => self.line(format!("jne {short}")),
            _ => return Err(fail(self.function, "operador booleano inválido")),
        }
        self.emit_expression(right, pending_moves)?;
        self.line(format!(
            "movq {}, %rax",
            field(self.value_storage(right)?, 0)
        ));
        self.line("testq %rax, %rax");
        self.line("setne %al");
        self.line("movzbq %al, %rax");
        self.line(format!("movq %rax, {}", field(destination, 0)));
        self.line(format!("jmp {done}"));
        self.label(short);
        self.line(format!(
            "movq ${}, {}",
            i32::from(op == FrontendBinaryOp::Or),
            field(destination, 0)
        ));
        self.label(done);
        Ok(())
    }

    fn emit_scalar_binary(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let left = self.value_storage(left)?;
        let right = self.value_storage(right)?;
        self.line(format!("movq {}, %rax", field(left, 0)));
        self.line(format!("movq {}, %rcx", field(right, 0)));
        match op {
            FrontendBinaryOp::Add | FrontendBinaryOp::Sub | FrontendBinaryOp::Mul => {
                self.line(match op {
                    FrontendBinaryOp::Add => "addq %rcx, %rax",
                    FrontendBinaryOp::Sub => "subq %rcx, %rax",
                    FrontendBinaryOp::Mul => "imulq %rcx, %rax",
                    _ => unreachable!(),
                });
                self.line("jo .Lvega_string_overflow");
            }
            FrontendBinaryOp::Eq
            | FrontendBinaryOp::Ne
            | FrontendBinaryOp::Lt
            | FrontendBinaryOp::Le
            | FrontendBinaryOp::Gt
            | FrontendBinaryOp::Ge => {
                self.line("cmpq %rcx, %rax");
                let instruction = match op {
                    FrontendBinaryOp::Eq => "sete",
                    FrontendBinaryOp::Ne => "setne",
                    FrontendBinaryOp::Lt => "setl",
                    FrontendBinaryOp::Le => "setle",
                    FrontendBinaryOp::Gt => "setg",
                    FrontendBinaryOp::Ge => "setge",
                    _ => unreachable!(),
                };
                self.line(format!("{instruction} %al"));
                self.line("movzbq %al, %rax");
            }
            FrontendBinaryOp::Div | FrontendBinaryOp::Rem => {
                return Err(fail(
                    self.function,
                    "Div/Rem aún no tienen lowering ASM String verificado",
                ))
            }
            FrontendBinaryOp::And | FrontendBinaryOp::Or => {
                return Err(fail(self.function, "operador booleano no soportado"))
            }
        }
        self.line(format!("movq %rax, {}", field(destination, 0)));
        Ok(())
    }

    fn emit_call(
        &mut self,
        call: ValueId,
        callee: FrontendCallable,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        let FrontendCallable::Named(name) = callee else {
            return Err(fail(
                self.function,
                "llamada de método sin lowering ASM String",
            ));
        };
        if name == "print" {
            if arguments.len() != 1 {
                return Err(fail(self.function, "print requiere un argumento"));
            }
            let argument = arguments[0];
            self.emit_expression(argument, pending_moves)?;
            match &self.expression(argument)?.ty {
                Type::String => {
                    let value = self.value_storage(argument)?;
                    let empty = self.fresh_label("print_string_empty");
                    self.line(format!("cmpq $0, {}", field(value, STRING_LEN)));
                    self.line(format!("je {empty}"));
                    self.line(format!("movq {}, %rdi", field(value, STRING_PTR)));
                    self.line("movq $1, %rsi");
                    self.line(format!("movq {}, %rdx", field(value, STRING_LEN)));
                    self.line("movq stdout@GOTPCREL(%rip), %rcx");
                    self.line("movq (%rcx), %rcx");
                    self.line("xorl %eax, %eax");
                    self.line("call fwrite@PLT");
                    self.label(empty);
                    self.line("movl $10, %edi");
                    self.line("call putchar@PLT");
                }
                Type::I64 => {
                    self.line(format!(
                        "movq {}, %rsi",
                        field(self.value_storage(argument)?, 0)
                    ));
                    self.line("leaq .Lvega_fmt_int(%rip), %rdi");
                    self.line("xorl %eax, %eax");
                    self.line("call printf@PLT");
                }
                Type::Bool => {
                    let is_true = self.fresh_label("print_true");
                    let done = self.fresh_label("print_bool_done");
                    self.line(format!(
                        "cmpq $0, {}",
                        field(self.value_storage(argument)?, 0)
                    ));
                    self.line(format!("jne {is_true}"));
                    self.line("leaq .Lvega_false(%rip), %rdi");
                    self.line("call puts@PLT");
                    self.line(format!("jmp {done}"));
                    self.label(is_true);
                    self.line("leaq .Lvega_true(%rip), %rdi");
                    self.line("call puts@PLT");
                    self.label(done);
                }
                other => return Err(fail(self.function, format!("print no soporta {:?}", other))),
            }
            return Ok(());
        }
        let callee_function = self
            .module
            .functions
            .iter()
            .find(|candidate| candidate.name == name)
            .ok_or_else(|| {
                fail(
                    self.function,
                    format!("llamada externa no soportada: {name}"),
                )
            })?;
        if arguments.len() != callee_function.params.len() {
            return Err(fail(
                self.function,
                format!("aridad incompatible para {name}"),
            ));
        }
        for (argument, parameter) in arguments.iter().zip(&callee_function.params) {
            if parameter.mode == ParamMode::Own {
                self.emit_owned_expression(*argument, pending_moves)?;
            } else {
                self.emit_expression(*argument, pending_moves)?;
            }
        }
        let mut register = 0usize;
        if callee_function.return_type == Type::String {
            if expression.ty != Type::String {
                return Err(fail(self.function, "tipo de retorno String incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        }
        for (index, (argument, parameter)) in
            arguments.iter().zip(&callee_function.params).enumerate()
        {
            let local = callee_function
                .locals
                .get(parameter.local.0 as usize)
                .filter(|local| local.id == parameter.local)
                .ok_or_else(|| {
                    fail(
                        self.function,
                        format!(
                            "parámetro LocalId {} inexistente en {name}",
                            parameter.local.0
                        ),
                    )
                })?;
            let argument_type = &self.expression(*argument)?.ty;
            if *argument_type != local.ty {
                return Err(fail(
                    self.function,
                    format!(
                        "argumento {} {:?} incompatible con parámetro '{}' {:?} en llamada a {name}",
                        index,
                        argument_type,
                        local.name,
                        local.ty
                    ),
                ));
            }
            if local.ty == Type::String {
                match parameter.mode {
                    ParamMode::Read => {
                        if register + 1 >= 6 {
                            return Err(fail(self.function, "llamada excede registros ABI"));
                        }
                        let source = self.value_storage(*argument)?;
                        self.line(format!(
                            "movq {}, {}",
                            field(source, STRING_PTR),
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        self.line(format!(
                            "movq {}, {}",
                            field(source, STRING_LEN),
                            crate::asm_codegen::ARG_REGS[register + 1]
                        ));
                        register += 2;
                    }
                    ParamMode::Own => {
                        if register >= 6
                            || self.expression(*argument)?.access != FrontendAccess::Own
                        {
                            return Err(fail(
                                self.function,
                                "argumento String own no tiene transferencia verificada",
                            ));
                        }
                        self.line(format!(
                            "leaq {}(%rbp), {}",
                            self.value_storage(*argument)?,
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        register += 1;
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro String mut no soportado"))
                    }
                }
            } else {
                if register >= 6 {
                    return Err(fail(self.function, "llamada excede registros ABI"));
                }
                self.line(format!(
                    "movq {}, {}",
                    field(self.value_storage(*argument)?, 0),
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            }
        }
        let target = self
            .symbols
            .get(&name)
            .ok_or_else(|| fail(self.function, format!("símbolo ausente para {name}")))?;
        self.line(format!("call {target}"));
        if expression.ty == Type::String {
            if callee_function.return_type != Type::String {
                return Err(fail(self.function, "retorno String incompatible"));
            }
        } else if expression.ty != Type::Unit {
            self.line(format!(
                "movq %rax, {}",
                field(self.value_storage(call)?, 0)
            ));
        }
        Ok(())
    }

    fn emit_terminator(
        &mut self,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        match terminator {
            OwnershipTerminator::Jump(target) => {
                self.line(format!("jmp {}", self.block_label(*target)))
            }
            OwnershipTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.emit_expression(*condition, pending_moves)?;
                self.line(format!(
                    "cmpq $0, {}",
                    field(self.value_storage(*condition)?, 0)
                ));
                self.line(format!("jne {}", self.block_label(*then_block)));
                self.line(format!("jmp {}", self.block_label(*else_block)));
            }
            OwnershipTerminator::Return(value) => {
                if let Some(value) = value {
                    match self.function.return_type {
                        Type::String => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .string_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret"))?,
                            );
                        }
                        Type::I64 | Type::Bool => {
                            self.emit_expression(*value, pending_moves)?;
                            self.line(format!(
                                "movq {}, %rax",
                                field(self.value_storage(*value)?, 0)
                            ));
                        }
                        _ => {
                            return Err(fail(
                                self.function,
                                "tipo de retorno no soportado por ASM String",
                            ))
                        }
                    }
                } else {
                    self.line("xorl %eax, %eax");
                }
                self.line(format!("jmp .Lvega_{}_return", self.function_index));
            }
            OwnershipTerminator::Unreachable => self.line("ud2"),
            other => {
                return Err(fail(
                    self.function,
                    format!("terminador CFG sin lowering ASM String: {other:?}"),
                ))
            }
        }
        Ok(())
    }
}
