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
const MAP_I64_WORDS: usize = 8;
const MAP_I64_LEN: usize = 1;
const MAP_I64_ACTIVE: usize = 7;

#[derive(Clone)]
struct Literal {
    label: String,
    bytes: Vec<u8>,
}

fn is_map_i64_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "Map" && args.as_slice() == [Type::I64, Type::I64]
    )
}

fn is_option_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ..
        } if head == "Option" && args.as_slice() == [Type::I64]
    )
}

fn frame_width(ty: &Type, mode: Option<ParamMode>) -> usize {
    if ty == &Type::String {
        if mode == Some(ParamMode::Read) {
            2
        } else {
            STRING_WORDS
        }
    } else if is_map_i64_i64(ty) {
        MAP_I64_WORDS
    } else if is_option_i64(ty) {
        2
    } else {
        1
    }
}

fn map_i64_runtime() -> &'static str {
    r#"
.pushsection .data
.balign 8
.Lvega_map_next_id:
    .quad 1
.popsection
.pushsection .bss
.balign 8
.Lvega_map_ids_created:
    .quad 0
.Lvega_map_ids_retired:
    .quad 0
.popsection

.type lg_map_i64_next_id, @function
lg_map_i64_next_id:
    movq $1, %rax
    lock xaddq %rax, .Lvega_map_next_id(%rip)
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    lock incq .Lvega_map_ids_created(%rip)
    ret
.size lg_map_i64_next_id, .-lg_map_i64_next_id

.type lg_map_i64_retire_id, @function
lg_map_i64_retire_id:
    movq (%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq $0, (%rdi)
    lock incq .Lvega_map_ids_retired(%rip)
    ret
.size lg_map_i64_retire_id, .-lg_map_i64_retire_id

.type lg_map_i64_verify_ids, @function
lg_map_i64_verify_ids:
    movq .Lvega_map_ids_created(%rip), %rax
    cmpq .Lvega_map_ids_retired(%rip), %rax
    jne .Lvega_map_ids_mismatch
    ret
.size lg_map_i64_verify_ids, .-lg_map_i64_verify_ids

.type lg_map_i64_init, @function
lg_map_i64_init:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $0, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $8, %rax
.Lvega_map_init_capacity:
    cmpq -16(%rbp), %rax
    jae .Lvega_map_init_allocate
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    jmp .Lvega_map_init_capacity
.Lvega_map_init_allocate:
    movabsq $0x0666666666666666, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq %rax, %rdi
    movq $40, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -56(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq $0, 8(%r10)
    movq -48(%rbp), %rax
    movq %rax, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 32(%r10)
    movq -32(%rbp), %rax
    movq %rax, 40(%r10)
    movq -40(%rbp), %rax
    movq %rax, 48(%r10)
    leaq 24(%r10), %rdi
    movq $8, %rsi
    xorl %edx, %edx
    call getrandom@PLT
    cmpq $8, %rax
    jne .Lvega_map_init_random_failure
    movq -8(%rbp), %r10
    movq $1, 56(%r10)
    leave
    ret
.Lvega_map_init_random_failure:
    movq -56(%rbp), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.size lg_map_i64_init, .-lg_map_i64_init

.type lg_map_i64_find, @function
lg_map_i64_find:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq 24(%rdi), %rax
    xorq -16(%rbp), %rax
    movq %rax, %rdx
    shrq $30, %rdx
    xorq %rdx, %rax
    movabsq $0xbf58476d1ce4e5b9, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $27, %rdx
    xorq %rdx, %rax
    movabsq $0x94d049bb133111eb, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $31, %rdx
    xorq %rdx, %rax
    movq -24(%rbp), %rcx
    decq %rcx
    andq %rcx, %rax
    movq %rax, -32(%rbp)
    movq $0, -40(%rbp)
    movq $0, -48(%rbp)
    movq $0, -56(%rbp)
.Lvega_map_find_loop:
    movq -32(%rbp), %rax
    leaq (%rax,%rax,4), %rcx
    shlq $3, %rcx
    addq 0(%rdi), %rcx
    movq %rcx, -56(%rbp)
    movq 0(%rcx), %rdx
    cmpq $0, %rdx
    je .Lvega_map_find_empty
    cmpq $2, %rdx
    je .Lvega_map_find_tombstone
    cmpq $1, %rdx
    jne .Lvega_map_runtime_failure
    movq 8(%rcx), %rdx
    cmpq -16(%rbp), %rdx
    je .Lvega_map_find_found
    jmp .Lvega_map_find_next
.Lvega_map_find_empty:
    movq -48(%rbp), %rax
    testq %rax, %rax
    cmovneq %rax, %rcx
    movq %rcx, %rax
    xorl %edx, %edx
    leave
    ret
.Lvega_map_find_tombstone:
    cmpq $0, -48(%rbp)
    jne .Lvega_map_find_next
    movq -56(%rbp), %rax
    movq %rax, -48(%rbp)
.Lvega_map_find_next:
    incq -40(%rbp)
    movq -40(%rbp), %rax
    cmpq -24(%rbp), %rax
    jae .Lvega_map_find_exhausted
    incq -32(%rbp)
    movq -24(%rbp), %rax
    decq %rax
    andq %rax, -32(%rbp)
    movq -8(%rbp), %rdi
    jmp .Lvega_map_find_loop
.Lvega_map_find_found:
    movq -56(%rbp), %rax
    movq $1, %rdx
    leave
    ret
.Lvega_map_find_exhausted:
    movq -48(%rbp), %rax
    xorl %edx, %edx
    leave
    ret
.size lg_map_i64_find, .-lg_map_i64_find

.type lg_map_i64_set, @function
lg_map_i64_set:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
.Lvega_map_set_find:
    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call lg_map_i64_find
    testq %rax, %rax
    je .Lvega_map_set_grow
    movq %rax, -32(%rbp)
    cmpq $1, %rdx
    je .Lvega_map_set_update
    movq -32(%rbp), %rax
    movq $1, 0(%rax)
    movq -16(%rbp), %rcx
    movq %rcx, 8(%rax)
    movq -24(%rbp), %rcx
    movq %rcx, 16(%rax)
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 24(%rcx)
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 32(%rcx)
    movq -8(%rbp), %rcx
    incq 8(%rcx)
    leave
    ret
.Lvega_map_set_update:
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 32(%rcx)
    movq -32(%rbp), %rdx
    movq -24(%rbp), %rcx
    movq %rcx, 16(%rdx)
    leave
    ret
.Lvega_map_set_grow:
    movq -8(%rbp), %rdi
    call lg_map_i64_resize
    jmp .Lvega_map_set_find
.size lg_map_i64_set, .-lg_map_i64_set

.type lg_map_i64_resize, @function
lg_map_i64_resize:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq 0(%rdi), %rax
    movq %rax, -16(%rbp)
    movq 16(%rdi), %rax
    movabsq $0x0333333333333333, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -40(%rbp)
    shlq $1, %rax
    movq %rax, -24(%rbp)
    movq %rax, %rdi
    movq $40, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq -24(%rbp), %rax
    movq %rax, 16(%r10)
    movq $0, 8(%r10)
    movq $0, -48(%rbp)
.Lvega_map_resize_loop:
    movq -48(%rbp), %rax
    cmpq -40(%rbp), %rax
    jge .Lvega_map_resize_done
    movq -48(%rbp), %rax
    leaq (%rax,%rax,4), %rcx
    shlq $3, %rcx
    addq -16(%rbp), %rcx
    movq %rcx, -56(%rbp)
    cmpq $1, 0(%rcx)
    jne .Lvega_map_resize_next
    movq 8(%rcx), %rsi
    movq -8(%rbp), %rdi
    call lg_map_i64_find
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -64(%rbp)
    movq -56(%rbp), %rcx
    movq -64(%rbp), %rdx
    movq 0(%rcx), %rax
    movq %rax, 0(%rdx)
    movq 8(%rcx), %rax
    movq %rax, 8(%rdx)
    movq 16(%rcx), %rax
    movq %rax, 16(%rdx)
    movq 24(%rcx), %rax
    movq %rax, 24(%rdx)
    movq 32(%rcx), %rax
    movq %rax, 32(%rdx)
    movq -8(%rbp), %rax
    incq 8(%rax)
.Lvega_map_resize_next:
    incq -48(%rbp)
    jmp .Lvega_map_resize_loop
.Lvega_map_resize_done:
    movq -16(%rbp), %rdi
    call free@PLT
    leave
    ret
.size lg_map_i64_resize, .-lg_map_i64_resize

.type lg_map_i64_get, @function
lg_map_i64_get:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_get_done
    movq -24(%rbp), %rcx
    movq $1, 0(%rcx)
    movq 16(%rax), %rdx
    movq %rdx, 8(%rcx)
.Lvega_map_get_done:
    leave
    ret
.size lg_map_i64_get, .-lg_map_i64_get

.type lg_map_i64_contains, @function
lg_map_i64_contains:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    call lg_map_i64_find
    movq %rdx, %rax
    leave
    ret
.size lg_map_i64_contains, .-lg_map_i64_contains

.type lg_map_i64_remove, @function
lg_map_i64_remove:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_remove_done
    movq %rax, -32(%rbp)
    movq -24(%rbp), %rcx
    movq $1, 0(%rcx)
    movq -32(%rbp), %rax
    movq 16(%rax), %rdx
    movq %rdx, 8(%rcx)
    leaq 24(%rax), %rdi
    call lg_map_i64_retire_id
    movq -32(%rbp), %rax
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
    movq -32(%rbp), %rax
    movq $2, 0(%rax)
    movq $0, 8(%rax)
    movq $0, 16(%rax)
    movq $0, 24(%rax)
    movq $0, 32(%rax)
    movq -8(%rbp), %rcx
    decq 8(%rcx)
.Lvega_map_remove_done:
    leave
    ret
.size lg_map_i64_remove, .-lg_map_i64_remove

.type lg_map_i64_clear, @function
lg_map_i64_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $0, -16(%rbp)
.Lvega_map_clear_loop:
    movq -16(%rbp), %rax
    movq -8(%rbp), %rcx
    cmpq 16(%rcx), %rax
    jae .Lvega_map_clear_done
    leaq (%rax,%rax,4), %rdx
    shlq $3, %rdx
    movq -8(%rbp), %rcx
    addq 0(%rcx), %rdx
    movq %rdx, -24(%rbp)
    cmpq $1, 0(%rdx)
    je .Lvega_map_clear_live
    cmpq $0, 0(%rdx)
    je .Lvega_map_clear_reset
    cmpq $2, 0(%rdx)
    jne .Lvega_map_runtime_failure
    jmp .Lvega_map_clear_reset
.Lvega_map_clear_live:
    movq -24(%rbp), %rax
    leaq 24(%rax), %rdi
    call lg_map_i64_retire_id
    movq -24(%rbp), %rax
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
.Lvega_map_clear_reset:
    movq -24(%rbp), %rcx
    movq $0, 0(%rcx)
    movq $0, 8(%rcx)
    movq $0, 16(%rcx)
    movq $0, 24(%rcx)
    movq $0, 32(%rcx)
    incq -16(%rbp)
    movq -8(%rbp), %rdi
    jmp .Lvega_map_clear_loop
.Lvega_map_clear_done:
    movq $0, 8(%rdi)
    leave
    ret
.size lg_map_i64_clear, .-lg_map_i64_clear

.type lg_map_i64_drop, @function
lg_map_i64_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    call lg_map_i64_clear
    movq -8(%rbp), %rax
    movq 0(%rax), %rdi
    testq %rdi, %rdi
    je .Lvega_map_drop_clear
    call free@PLT
.Lvega_map_drop_clear:
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    movq $0, 56(%rdi)
    leave
    ret
.size lg_map_i64_drop, .-lg_map_i64_drop
"#
}

#[derive(Clone)]
struct Frame {
    locals: Vec<isize>,
    values: Vec<isize>,
    string_return_pointer: Option<isize>,
    map_return_pointer: Option<isize>,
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
            locals.push(allocate(frame_width(&local.ty, local.parameter))?);
        }
        let mut values = Vec::with_capacity(function.expressions.len());
        for expression in &function.expressions {
            values.push(allocate(frame_width(&expression.ty, None))?);
        }
        let string_return_pointer = if function.return_type == Type::String {
            Some(allocate(1)?)
        } else {
            None
        };
        let map_return_pointer = if is_map_i64_i64(&function.return_type) {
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
            map_return_pointer,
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
    let mut symbols = HashMap::new();
    let mut used_symbols = BTreeSet::new();
    let mut literals = HashMap::<AllocationId, Literal>::new();
    let mut contains_string = false;
    let mut contains_map = false;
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
            ) && !is_map_i64_i64(&function.return_type)
        {
            return Err(vec![fail(
                function,
                "firma, atributos o ejecución async sin lowering String nativo",
            )]);
        }
        for local in &function.locals {
            if !matches!(local.ty, Type::Unit | Type::Bool | Type::I64 | Type::String)
                && !is_map_i64_i64(&local.ty)
                && !is_option_i64(&local.ty)
            {
                let message = if matches!(
                    &local.ty,
                    Type::Vega { head, .. } if head == "Map"
                ) {
                    format!("ASM solo admite Map[Int, Int], recibió {:?}", local.ty)
                } else {
                    format!("tipo local no soportado: {:?}", local.ty)
                };
                return Err(vec![fail(function, message)]);
            }
            if local.parameter == Some(ParamMode::Mut) {
                return Err(vec![fail(
                    function,
                    "parámetros mut no tienen ABI String nativo",
                )]);
            }
            if is_map_i64_i64(&local.ty) && local.parameter == Some(ParamMode::Mut) {
                return Err(vec![fail(function, "parámetro Map mut no soportado")]);
            }
            contains_string |= local.ty == Type::String;
            contains_map |= is_map_i64_i64(&local.ty);
        }
        contains_string |= function.return_type == Type::String;
        contains_map |= is_map_i64_i64(&function.return_type);
        contains_string |= function
            .expressions
            .iter()
            .any(|expression| expression.ty == Type::String);
        contains_map |= function
            .expressions
            .iter()
            .any(|expression| is_map_i64_i64(&expression.ty));
        if resources.functions[index]
            .owner_model
            .definitions
            .iter()
            .any(|definition| definition.ty != Type::String && !is_map_i64_i64(&definition.ty))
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
    if drop_plans.values().any(|plan| {
        plan.root != LayoutType::String
            && plan.root
                != (LayoutType::Named {
                    name: "Map".into(),
                    args: vec![LayoutType::I64, LayoutType::I64],
                })
    }) {
        return Err(vec![
            "backend ASM Resource no tiene Drop glue para el tipo propietario solicitado".into(),
        ]);
    }
    if !contains_string && !contains_map {
        return Err(vec![
            "backend ASM Resource se invocó sin recursos String o Map compatibles".into(),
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
        "        .section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_true:\n    .string \"true\"\n.Lvega_false:\n    .string \"false\"\n.Lvega_alloc_error:\n    .ascii \"panic: fallo al concatenar String\\n\"\n.Lvega_overflow_error:\n    .ascii \"panic: String demasiado grande para concatenar\\n\"\n.Lvega_owner_error:\n    .ascii \"panic: estado de String propietario invalido\\n\"\n.Lvega_map_error:\n            .ascii \"panic: estado o asignacion de Map invalido\\n\"\n.Lvega_map_ids_error:\n    .ascii \"panic: Map element identity leak\\n\"\n.Lvega_option_error:\n    .ascii \"panic: unwrap de Option[Int] sin valor\\n\"\n",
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
    if contains_map {
        output.push_str(map_i64_runtime());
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
    jmp .Lvega_string_exit
.Lvega_map_runtime_failure:
    movq $2, %rdi
    leaq .Lvega_map_error(%rip), %rsi
    movq $43, %rdx
    jmp .Lvega_string_exit
.Lvega_map_ids_mismatch:
    movq $2, %rdi
    leaq .Lvega_map_ids_error(%rip), %rsi
    movq $33, %rdx
    jmp .Lvega_string_exit
.Lvega_option_unwrap_failure:
    movq $2, %rdi
    leaq .Lvega_option_error(%rip), %rsi
    movq $39, %rdx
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
    allocated_maps: BTreeSet<ValueId>,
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
                } else if let ResourceInstruction::Allocate {
                    value,
                    owner_slot: Some(local),
                    kind: crate::resource_ir::ContainerKind::Map,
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
            allocated_maps: BTreeSet::new(),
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

    fn map_storage(&self, id: ValueId) -> Result<isize, String> {
        let expression = self.expression(id)?;
        if !is_map_i64_i64(&expression.ty) {
            return Err(fail(
                self.function,
                format!("Map no soportado: {:?}", expression.ty),
            ));
        }
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            if !is_map_i64_i64(&self.local_type(*local)?.ty) {
                return Err(fail(self.function, "local Map con tipo incoherente"));
            }
            return self.frame.local(*local);
        }
        self.value_storage(id)
    }

    fn owner_for(&self, value: ValueId) -> Result<crate::owner_model::OwnerId, String> {
        let ty = &self.expression(value)?.ty;
        self.resources
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value && &binding.ty == ty)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| {
                fail(
                    self.function,
                    format!("ValueId {} sin OwnerId verificado", value.0),
                )
            })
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
            } else if is_map_i64_i64(&local.ty) || is_option_i64(&local.ty) {
                let base = self.frame.locals[index];
                for field_index in 0..frame_width(&local.ty, local.parameter) {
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
            } else if is_map_i64_i64(&expression.ty) || is_option_i64(&expression.ty) {
                let base = self.frame.value(expression.id)?;
                for field_index in 0..frame_width(&expression.ty, None) {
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
        } else if is_map_i64_i64(&self.function.return_type) {
            let return_slot = self
                .frame
                .map_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno Map"))?;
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
            } else if is_map_i64_i64(&local.ty) {
                if register >= 6 {
                    return Err(fail(self.function, "ABI Map excede seis registros"));
                }
                let source_register = crate::asm_codegen::ARG_REGS[register];
                match parameter.mode {
                    ParamMode::Read => {
                        self.copy_map_from_pointer(source_register, base);
                    }
                    ParamMode::Own => {
                        self.move_map_from_pointer(source_register, base);
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro Map mut no soportado"));
                    }
                }
                register += 1;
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

    fn move_map_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn copy_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", MAP_I64_ACTIVE * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
    }

    fn move_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.copy_map_from_pointer(source_register, destination);
        self.line(format!("movq {}, %r10", source_register));
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_map_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn emit_map_drop(&mut self, base: isize, block: u32, instruction: usize, conditional: bool) {
        let done = format!(
            ".Lvega_{}_map_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let active = format!(
            ".Lvega_{}_map_drop_{}_{}_active",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $1, {}", field(base, MAP_I64_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("leaq {}(%rbp), %rdi", base));
        self.line("call lg_map_i64_drop");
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
            ResourceInstruction::Allocate {
                value,
                owner_slot,
                kind: crate::resource_ir::ContainerKind::Map,
                capacity,
                ..
            } => {
                if !is_map_i64_i64(&self.expression(*value)?.ty) {
                    return Err(fail(
                        self.function,
                        "ASM solo admite Allocate para Map[Int, Int]",
                    ));
                }
                let owner = self.owner_for(*value)?;
                let destination = owner_slot
                    .map(|local| self.frame.local(local))
                    .transpose()?
                    .unwrap_or(self.value_storage(*value)?);
                self.line(format!("leaq {}(%rbp), %rdi", destination));
                self.line(format!("movq ${capacity}, %rsi"));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                self.line("call lg_map_i64_init");
                self.allocated_maps.insert(*value);
            }
            ResourceInstruction::MapInsert {
                container,
                key,
                value,
                key_id,
                value_id,
            } => self.emit_map_insert(*container, *key, *value, *key_id, *value_id)?,
            ResourceInstruction::MapRead {
                call,
                container,
                operation,
                arguments,
            } => self.emit_map_read(*call, *container, *operation, arguments)?,
            ResourceInstruction::MapMutate {
                call,
                container,
                operation,
                arguments,
                inserted_key_id,
                inserted_value_id,
            } => self.emit_map_mutate(
                *call,
                *container,
                *operation,
                arguments,
                *inserted_key_id,
                *inserted_value_id,
            )?,
            ResourceInstruction::MoveOwner { place } => {
                let ty = &self.local_type(place.local)?.ty;
                if !place.projections.is_empty() || (ty != &Type::String && !is_map_i64_i64(ty)) {
                    return Err(fail(
                        self.function,
                        "MoveOwner ASM solo admite slots String o Map[Int, Int] raíz",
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
                if !place.projections.is_empty() || (*ty != Type::String && !is_map_i64_i64(ty)) {
                    return Err(fail(
                        self.function,
                        "DropOwner ASM solo admite slots String o Map[Int, Int] raíz",
                    ));
                }
                if matches!(terminator, OwnershipTerminator::Return(Some(value)) if self.returns_from_local(*value, place.local))
                {
                    return Ok(());
                }
                let base = self.frame.local(place.local)?;
                if *ty == Type::String {
                    self.emit_drop(base, block, instruction_index, *conditional);
                } else {
                    self.emit_map_drop(base, block, instruction_index, *conditional);
                }
            }
            ResourceInstruction::AssignOwner {
                local,
                value,
                replaces_owner,
            } => {
                let local_ty = self.local_type(*local)?.ty.clone();
                let value_ty = &self.expression(*value)?.ty;
                if &local_ty != value_ty
                    || self.local_type(*local)?.parameter == Some(ParamMode::Read)
                    || (!local_ty.is_resource()
                        && !matches!(&local_ty, Type::I64 | Type::Bool)
                        && !is_option_i64(&local_ty))
                    || (local_ty.is_resource()
                        && local_ty != Type::String
                        && !is_map_i64_i64(&local_ty))
                {
                    return Err(fail(
                        self.function,
                        format!(
                            "AssignOwner no soportado o incompatible, obtuvo local {local_ty:?} y valor {value_ty:?}"
                        ),
                    ));
                }
                if !local_ty.is_resource() {
                    self.emit_expression(*value, pending_moves)?;
                    for index in 0..frame_width(&local_ty, None) {
                        self.line(format!(
                            "movq {}, %rax",
                            field(self.value_storage(*value)?, index)
                        ));
                        self.line(format!(
                            "movq %rax, {}",
                            field(self.frame.local(*local)?, index)
                        ));
                    }
                    return Ok(());
                }
                if is_map_i64_i64(&local_ty) {
                    let destination = self.frame.local(*local)?;
                    let source = self.map_storage(*value)?;
                    if source == destination {
                        return Ok(());
                    }
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_map_drop(destination, block, instruction_index, true);
                    } else {
                        self.line(format!("cmpq $0, {}", field(destination, MAP_I64_ACTIVE)));
                        self.line("jne .Lvega_string_invalid_owner");
                    }
                    self.move_map_record(source, destination);
                    return Ok(());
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
                let local_ty = self.local_type(*local)?.ty.clone();
                if (!matches!(local_ty, Type::I64 | Type::Bool) && !is_option_i64(&local_ty))
                    || self.expression(*value)?.ty != local_ty
                {
                    return Err(fail(
                        self.function,
                        "AssignLocal solo admite Int, Bool y Option[Int]",
                    ));
                }
                self.emit_expression(*value, pending_moves)?;
                let width = frame_width(&local_ty, None);
                for index in 0..width {
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(*value)?, index)
                    ));
                    self.line(format!(
                        "movq %rax, {}",
                        field(self.frame.local(*local)?, index)
                    ));
                }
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

    fn emit_map_insert(
        &mut self,
        container: ValueId,
        key: ValueId,
        value: ValueId,
        key_id: crate::resource_ir::DynamicElementId,
        value_id: crate::resource_ir::DynamicElementId,
    ) -> Result<(), String> {
        if !is_map_i64_i64(&self.expression(container)?.ty)
            || self.expression(key)?.ty != Type::I64
            || self.expression(value)?.ty != Type::I64
            || key_id.container != container
            || key_id.role != crate::resource_ir::ElementRole::MapKey
            || value_id.container != container
            || value_id.role != crate::resource_ir::ElementRole::MapValue
            || key_id == value_id
        {
            return Err(fail(
                self.function,
                "MapInsert no conserva tipos o identidades independientes",
            ));
        }
        self.emit_expression(key, &mut BTreeSet::new())?;
        self.emit_expression(value, &mut BTreeSet::new())?;
        let map = self.map_storage(container)?;
        self.line(format!("leaq {}(%rbp), %rdi", map));
        self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
        self.line(format!(
            "movq {}, %rdx",
            field(self.value_storage(value)?, 0)
        ));
        self.line("call lg_map_i64_set");
        Ok(())
    }

    fn emit_map_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapReadOperation,
        arguments: &[ValueId],
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        let FrontendExpressionKind::Call {
            callee: FrontendCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = expression.kind
        else {
            return Err(fail(
                self.function,
                format!("MapRead ValueId {} no referencia una llamada", call.0),
            ));
        };
        if receiver != container
            || call_arguments != arguments
            || !is_map_i64_i64(&self.expression(container)?.ty)
        {
            return Err(fail(
                self.function,
                "MapRead no coincide con su receptor, tipo o argumentos",
            ));
        }
        let map = self.map_storage(container)?;
        match operation {
            crate::resource_ir::MapReadOperation::Get
                if name == "get"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && is_option_i64(&expression.ty) =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                self.line("call lg_map_i64_get");
            }
            crate::resource_ir::MapReadOperation::ContainsKey
                if name == "contains_key"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && expression.ty == Type::Bool =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                self.line("call lg_map_i64_contains");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::Len
                if name == "len" && arguments.is_empty() && expression.ty == Type::I64 =>
            {
                self.line(format!("movq {}, %rax", field(map, MAP_I64_LEN)));
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::IsEmpty
                if name == "is_empty" && arguments.is_empty() && expression.ty == Type::Bool =>
            {
                self.line(format!("cmpq $0, {}", field(map, MAP_I64_LEN)));
                self.line("sete %al");
                self.line("movzbq %al, %rax");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::Keys
            | crate::resource_ir::MapReadOperation::Values => {
                return Err(fail(
                    self.function,
                    format!("Map.{name} requiere List[Int] ASM, todavía no soportado"),
                ));
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("MapRead {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_map_mutate(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapOperation,
        arguments: &[ValueId],
        inserted_key_id: Option<crate::resource_ir::DynamicElementId>,
        inserted_value_id: Option<crate::resource_ir::DynamicElementId>,
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        let FrontendExpressionKind::Call {
            callee: FrontendCallable::Method { receiver, name },
            arguments: call_arguments,
            argument_modes,
            ..
        } = expression.kind
        else {
            return Err(fail(
                self.function,
                format!("MapMutate ValueId {} no referencia una llamada", call.0),
            ));
        };
        if receiver != container
            || call_arguments != arguments
            || !is_map_i64_i64(&self.expression(container)?.ty)
        {
            return Err(fail(
                self.function,
                "MapMutate no coincide con su receptor, tipo o argumentos",
            ));
        }
        let map = self.map_storage(container)?;
        match operation {
            crate::resource_ir::MapOperation::Insert
                if name == "insert"
                    && arguments.len() == 2
                    && self.expression(arguments[0])?.ty == Type::I64
                    && self.expression(arguments[1])?.ty == Type::I64
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own, ParamMode::Own]
                    && inserted_key_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapKey
                    })
                    && inserted_value_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapValue
                    })
                    && inserted_key_id != inserted_value_id =>
            {
                let key = arguments[0];
                let value = arguments[1];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.emit_expression(value, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                self.line(format!(
                    "movq {}, %rdx",
                    field(self.value_storage(value)?, 0)
                ));
                self.line("call lg_map_i64_set");
            }
            crate::resource_ir::MapOperation::Remove
                if name == "remove"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && is_option_i64(&expression.ty)
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                self.line("call lg_map_i64_remove");
            }
            crate::resource_ir::MapOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line("call lg_map_i64_clear");
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("MapMutate {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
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
            FrontendExpressionKind::Map(_) => {
                if !self.allocated_maps.contains(&id) {
                    return Err(fail(
                        self.function,
                        format!("Map ValueId {} carece de Allocate verificado", id.0),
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
                    ty if is_option_i64(&ty) => {
                        for index in 0..2 {
                            self.line(format!("movq {}, %rax", field(source, index)));
                            self.line(format!("movq %rax, {}", field(destination, index)));
                        }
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
            | FrontendExpressionKind::List(_) => {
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
        if is_map_i64_i64(&expression.ty) {
            if let FrontendExpressionKind::Local(local) = expression.kind {
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                self.move_map_record(source, destination);
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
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
        let name = match callee {
            FrontendCallable::Method { receiver, name }
                if name == "unwrap"
                    && arguments.is_empty()
                    && is_option_i64(&self.expression(receiver)?.ty)
                    && expression.ty == Type::I64 =>
            {
                self.emit_expression(receiver, pending_moves)?;
                let source = self.value_storage(receiver)?;
                self.line(format!("cmpq $1, {}", field(source, 0)));
                self.line("jne .Lvega_option_unwrap_failure");
                self.line(format!("movq {}, %rax", field(source, 1)));
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
                return Ok(());
            }
            FrontendCallable::Named(name) => name,
            _ => {
                return Err(fail(
                    self.function,
                    "llamada de método sin lowering ASM Resource",
                ))
            }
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
            } else if is_map_i64_i64(&self.expression(*argument)?.ty) {
                self.map_storage(*argument)?;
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
        } else if is_map_i64_i64(&callee_function.return_type) {
            if !is_map_i64_i64(&expression.ty) {
                return Err(fail(self.function, "tipo de retorno Map incoherente"));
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
            } else if is_map_i64_i64(&local.ty) {
                if register >= 6 || self.expression(*argument)?.ty != local.ty {
                    return Err(fail(
                        self.function,
                        "argumento Map incompatible o ABI excedido",
                    ));
                }
                if parameter.mode == ParamMode::Own
                    && self.expression(*argument)?.access != FrontendAccess::Own
                {
                    return Err(fail(
                        self.function,
                        "argumento Map own no tiene transferencia verificada",
                    ));
                }
                let source = if parameter.mode == ParamMode::Own {
                    self.value_storage(*argument)?
                } else {
                    self.map_storage(*argument)?
                };
                self.line(format!(
                    "leaq {}(%rbp), {}",
                    source,
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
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
        } else if is_map_i64_i64(&expression.ty) {
            if !is_map_i64_i64(&callee_function.return_type) {
                return Err(fail(self.function, "retorno Map incompatible"));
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
                    match &self.function.return_type {
                        Type::String => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .string_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret"))?,
                            );
                        }
                        ty if is_map_i64_i64(ty) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_map_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame.map_return_pointer.ok_or_else(|| {
                                    fail(self.function, "falta slot de retorno Map")
                                })?,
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
                if self.function.name == "main"
                    && self.resources.blocks.iter().any(|block| {
                        block.instructions.iter().any(|instruction| {
                            matches!(
                                instruction,
                                ResourceInstruction::Allocate {
                                    kind: crate::resource_ir::ContainerKind::Map,
                                    ..
                                }
                            )
                        })
                    })
                {
                    self.line("call lg_map_i64_verify_ids");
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
