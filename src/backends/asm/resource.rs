use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ownership_cfg::OwnershipTerminator;
use crate::resource_ir::{AllocationId, ResourceInstruction, ResourceSsaFunction};
use crate::verified_ir::{FrontendBinaryOp, LayoutType, LocalId, ParamMode, Type, ValueId};

#[path = "resource/capability_inventory.rs"]
mod capability_inventory;
#[path = "resource/module_plan.rs"]
mod module_plan;
#[path = "resource/runtime.rs"]
mod runtime;
#[path = "resource/validation.rs"]
mod validation;
use capability_inventory::*;
use module_plan::{build_module_plan, ResourceModulePlan};
use runtime::{
    list_runtime_for, map_i64_projection_runtime, map_i64_runtime, map_runtime_for, string_runtime,
    struct_drop_runtime_for,
};
use validation::validate_resource_input;

const STRING_WORDS: usize = 7;
const STRING_PTR: usize = 0;
const STRING_LEN: usize = 1;
const STRING_HEAP: usize = 2;
const STRING_OWNER_FUNCTION: usize = 3;
const STRING_OWNER_INDEX: usize = 4;
const STRING_OWNER_KIND: usize = 5;
const STRING_ACTIVE: usize = 6;
const MAP_I64_WORDS: usize = 9;
const MAP_I64_LEN: usize = 1;
const MAP_I64_ACTIVE: usize = 7;
const LIST_I64_WORDS: usize = 8;
const LIST_I64_LEN: usize = 2;
const LIST_I64_CAP: usize = 3;
const LIST_I64_ACTIVE: usize = 7;
const STRUCT_HEADER_WORDS: usize = 4;

#[derive(Clone)]
struct Literal {
    label: String,
    bytes: Vec<u8>,
}

include!("resource/type_helpers.rs");

include!("resource/layout_helpers.rs");

include!("resource/resource_type_support.rs");

include!("resource/frame_support.rs");

include!("resource/module_emission.rs");

struct FunctionEmitter<'a> {
    function: &'a ResourceSsaFunction,
    resources: &'a ResourceSsaFunction,
    module: &'a [ResourceSsaFunction],
    drop_plans: &'a BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
    symbols: &'a HashMap<String, String>,
    literals: &'a HashMap<AllocationId, Literal>,
    value_slots: HashMap<ValueId, LocalId>,
    frame: Frame,
    function_index: usize,
    emitted: BTreeSet<ValueId>,
    allocated_literals: BTreeSet<ValueId>,
    allocated_maps: BTreeSet<ValueId>,
    allocated_lists: BTreeSet<ValueId>,
    body: String,
    next_label: usize,
}

include!("resource/function_emitter/frame_setup_01.rs");

include!("resource/function_emitter/module_emission_01.rs");

include!("resource/function_emitter/ownership_01.rs");
include!("resource/function_emitter/ownership_02.rs");
include!("resource/function_emitter/ownership_03.rs");

impl<'a> FunctionEmitter<'a> {
    fn emit_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
        block: u32,
        instruction_index: usize,
    ) -> Result<(), String> {
        match instruction {
            ResourceInstruction::AllocateString { .. }
            | ResourceInstruction::Allocate { .. }
            | ResourceInstruction::ConstructStruct { .. }
            | ResourceInstruction::ConstructResult { .. }
            | ResourceInstruction::MapInsert { .. }
            | ResourceInstruction::MapRead { .. }
            | ResourceInstruction::ListRead { .. }
            | ResourceInstruction::ListClone { .. }
            | ResourceInstruction::MapClone { .. }
            | ResourceInstruction::MapMutate { .. }
            | ResourceInstruction::ListMutate { .. }
            | ResourceInstruction::ListInsert { .. } => {
                self.emit_allocation_collection_instruction(instruction, pending_moves)?
            }
            ResourceInstruction::MoveOwner { .. }
            | ResourceInstruction::DropOwner { .. }
            | ResourceInstruction::AssignOwner { .. } => self.emit_owner_instruction(
                instruction,
                terminator,
                pending_moves,
                block,
                instruction_index,
            )?,
            ResourceInstruction::AssignLocal { .. }
            | ResourceInstruction::AssignPlace { .. }
            | ResourceInstruction::AssumeVariant { .. }
            | ResourceInstruction::BindPattern { .. } => {
                self.emit_assignment_instruction(instruction, pending_moves)?
            }
            ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                self.emit_expression(*call, pending_moves)?;
            }
            ResourceInstruction::InitializeOwner { .. }
            | ResourceInstruction::ReadOwner { .. }
            | ResourceInstruction::BorrowOwner { .. }
            | ResourceInstruction::EndResourceBorrow { .. } => {}
            ResourceInstruction::Const { .. }
            | ResourceInstruction::LoadCopy { .. }
            | ResourceInstruction::Store { .. }
            | ResourceInstruction::MoveOut { .. }
            | ResourceInstruction::Borrow { .. }
            | ResourceInstruction::EndBorrow { .. }
            | ResourceInstruction::Unary { .. }
            | ResourceInstruction::Binary { .. }
            | ResourceInstruction::Call { .. }
            | ResourceInstruction::Print { .. }
            | ResourceInstruction::Drop { .. } => {
                return Err(fail(
                    self.function,
                    format!("instrucción scalar fuera del dispatch Resource ASM: {instruction:?}"),
                ))
            }
        }
        Ok(())
    }
}

include!("resource/function_emitter/collections_01.rs");
include!("resource/function_emitter/collections_02.rs");
include!("resource/function_emitter/collections_03.rs");

include!("resource/function_emitter/expressions_01.rs");
include!("resource/function_emitter/expressions_02.rs");
include!("resource/function_emitter/expressions_03.rs");

impl<'a> FunctionEmitter<'a> {
    fn emit_call(
        &mut self,
        call: ValueId,
        callee: crate::resource_ir::ResourceCallable,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        if self.emit_named_builtin_call(call, &expression, &callee, arguments, pending_moves)? {
            return Ok(());
        }
        if self.emit_builtin_method_call(call, &expression, &callee, arguments, pending_moves)? {
            return Ok(());
        }
        let Some(name) =
            self.emit_unwrap_or_named_call(call, &expression, callee, arguments, pending_moves)?
        else {
            return Ok(());
        };
        if self.emit_print_call(&name, arguments, pending_moves)? {
            return Ok(());
        }
        self.emit_vega_call(call, &expression, name, arguments, pending_moves)
    }

    fn emit_terminator(
        &mut self,
        block_id: u32,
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
            OwnershipTerminator::ForNext { .. } => {
                self.emit_for_next_terminator(block_id, terminator)?;
            }
            OwnershipTerminator::Match { .. } => {
                self.emit_match_terminator(terminator, pending_moves)?;
            }
            OwnershipTerminator::Try { .. } => {
                self.emit_try_terminator(terminator, pending_moves)?;
            }
            OwnershipTerminator::Propagate { .. } => {
                self.emit_propagate_terminator(terminator)?;
            }
            OwnershipTerminator::Return { .. } => {
                self.emit_return_terminator(terminator, pending_moves)?;
            }
            OwnershipTerminator::Unreachable => self.line("ud2"),
        }
        Ok(())
    }
}

include!("resource/function_emitter/terminator_for_next.rs");
include!("resource/function_emitter/terminator_match.rs");
include!("resource/function_emitter/terminator_try.rs");
include!("resource/function_emitter/terminator_propagate.rs");
include!("resource/function_emitter/terminator_return.rs");
include!("resource/function_emitter/allocation_collection_instructions.rs");
include!("resource/function_emitter/owner_instructions.rs");
include!("resource/function_emitter/assignment_instructions.rs");
include!("resource/function_emitter/call_arguments.rs");
include!("resource/function_emitter/call_named.rs");
include!("resource/function_emitter/call_method.rs");
include!("resource/function_emitter/call_unwrap.rs");
include!("resource/function_emitter/call_print.rs");
include!("resource/function_emitter/call_direct.rs");

#[cfg(test)]
#[path = "resource/capability_inventory_tests.rs"]
mod capability_inventory_tests;
