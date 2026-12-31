use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ownership_cfg::OwnershipTerminator;
use crate::resource_ir::{AllocationId, ResourceSsaFunction};
use crate::verified_ir::{LayoutType, LocalId, ValueId};

#[path = "resource/instruction_emission.rs"]
mod instruction_emission;

#[path = "resource/function_emitter/aggregate_construction.rs"]
mod aggregate_construction;
#[path = "resource/function_emitter/allocation_collection_instructions.rs"]
mod allocation_collection_instructions;
#[path = "resource/function_emitter/assignment_instructions.rs"]
mod assignment_instructions;
#[path = "resource/function_emitter/binary_operations.rs"]
mod binary_operations;
#[path = "resource/function_emitter/call_arguments.rs"]
mod call_arguments;
#[path = "resource/function_emitter/call_direct.rs"]
mod call_direct;
#[path = "resource/function_emitter/call_method.rs"]
mod call_method;
#[path = "resource/function_emitter/call_named.rs"]
mod call_named;
#[path = "resource/function_emitter/call_print.rs"]
mod call_print;
#[path = "resource/function_emitter/call_unwrap.rs"]
mod call_unwrap;
#[path = "resource/capability_inventory.rs"]
mod capability_inventory;
#[path = "resource/function_emitter/collection_transfers.rs"]
mod collection_transfers;
#[path = "resource/function_emitter/drop_emission.rs"]
mod drop_emission;
#[path = "resource/function_emitter/emitter_context.rs"]
mod emitter_context;
#[path = "resource/function_emitter/expression_dispatch.rs"]
mod expression_dispatch;
#[path = "resource/function_emitter/expression_once.rs"]
mod expression_once;
#[path = "resource/frame_support.rs"]
mod frame_support;
#[path = "resource/function_emitter/function_body_emission.rs"]
mod function_body_emission;
#[path = "resource/imports.rs"]
mod imports;
#[path = "resource/layout_helpers.rs"]
mod layout_helpers;
#[path = "resource/function_emitter/list_operations.rs"]
mod list_operations;
#[path = "resource/function_emitter/map_operations.rs"]
mod map_operations;
#[path = "resource/function_emitter/map_reads.rs"]
mod map_reads;
#[path = "resource/module_emission.rs"]
mod module_emission;
#[path = "resource/module_plan.rs"]
mod module_plan;
#[path = "resource/function_emitter/owned_value_emission.rs"]
mod owned_value_emission;
#[path = "resource/function_emitter/owner_instructions.rs"]
mod owner_instructions;
#[path = "resource/function_emitter/owner_transfers.rs"]
mod owner_transfers;
#[path = "resource/resource_type_support.rs"]
mod resource_type_support;
#[path = "resource/runtime.rs"]
mod runtime;
#[path = "resource/function_emitter/string_construction.rs"]
mod string_construction;
#[path = "resource/function_emitter/string_conversion.rs"]
mod string_conversion;
#[path = "resource/function_emitter/struct_drop_emission.rs"]
mod struct_drop_emission;
#[path = "resource/function_emitter/terminator_for_next.rs"]
mod terminator_for_next;
#[path = "resource/function_emitter/terminator_match.rs"]
mod terminator_match;
#[path = "resource/function_emitter/terminator_propagate.rs"]
mod terminator_propagate;
#[path = "resource/function_emitter/terminator_return.rs"]
mod terminator_return;
#[path = "resource/function_emitter/terminator_try.rs"]
mod terminator_try;
#[path = "resource/type_helpers.rs"]
mod type_helpers;
#[path = "resource/validation.rs"]
mod validation;
use frame_support::{fail, field, Frame};
pub(crate) use module_emission::generate;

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

#[cfg(test)]
#[path = "resource/capability_inventory_tests.rs"]
mod capability_inventory_tests;
