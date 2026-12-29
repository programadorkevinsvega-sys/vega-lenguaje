//! Backend C directo para el subconjunto verificado de Resource SSA.
//! No recibe AST ni reconstruye decisiones de ownership.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::resource_ir::{ResourceInstruction, ResourceSsaFunction, ResourceSsaModule};
#[cfg(test)]
use crate::verified_ir::FrontendModule;
use crate::verified_ir::{FrontendBinaryOp, ParamMode, Type, ValueId};

const MAP_TEMPLATE: &str = include_str!("../../map_template.h");

#[path = "resource/type_support.rs"]
mod type_support;
use type_support::*;
#[path = "resource/layout_declarations.rs"]
mod layout_declarations;
#[path = "resource/value_support.rs"]
mod value_support;
use layout_declarations::*;
#[path = "resource/layout_drop.rs"]
mod layout_drop;
use layout_drop::*;
#[path = "resource/runtime_helpers.rs"]
mod runtime_helpers;
use runtime_helpers::*;
#[path = "resource/list_helpers.rs"]
mod list_helpers;
use list_helpers::*;
#[path = "resource/allocation_instructions.rs"]
mod allocation_instructions;
#[path = "resource/api.rs"]
mod api;
#[path = "resource/binary_expression.rs"]
mod binary_expression;
#[path = "resource/call_expression.rs"]
mod call_expression;
#[path = "resource/direct_call.rs"]
mod direct_call;
#[path = "resource/expression_dispatch.rs"]
mod expression_dispatch;
#[path = "resource/external_call.rs"]
mod external_call;
#[path = "resource/field_expression.rs"]
mod field_expression;
#[path = "resource/for_next_terminator.rs"]
mod for_next_terminator;
#[path = "resource/function_emit.rs"]
mod function_emit;
#[path = "resource/function_emitter_new.rs"]
mod function_emitter_new;
#[cfg(test)]
#[path = "resource/generated_drop_tests.rs"]
mod generated_drop_tests;
#[path = "resource/index_expression.rs"]
mod index_expression;
#[path = "resource/instruction_emitter.rs"]
mod instruction_emitter;
#[path = "resource/list_methods.rs"]
mod list_methods;
#[path = "resource/list_mutation.rs"]
mod list_mutation;
#[path = "resource/local_expression.rs"]
mod local_expression;
#[path = "resource/map_insert.rs"]
mod map_insert;
#[path = "resource/map_method_support.rs"]
mod map_method_support;
#[path = "resource/map_mutation.rs"]
mod map_mutation;
#[path = "resource/map_read.rs"]
mod map_read;
#[path = "resource/match_terminator.rs"]
mod match_terminator;
#[path = "resource/method_call.rs"]
mod method_call;
#[path = "resource/method_call_support.rs"]
mod method_call_support;
#[path = "resource/named_call_support.rs"]
mod named_call_support;
#[path = "resource/net_owner_methods.rs"]
mod net_owner_methods;
#[path = "resource/option_i64_match.rs"]
mod option_i64_match;
#[path = "resource/option_map_helpers.rs"]
mod option_map_helpers;
#[path = "resource/option_result_methods.rs"]
mod option_result_methods;
#[path = "resource/owner_construction.rs"]
mod owner_construction;
#[path = "resource/owner_drop_assign.rs"]
mod owner_drop_assign;
#[path = "resource/owner_moves.rs"]
mod owner_moves;
#[path = "resource/owner_reads.rs"]
mod owner_reads;
#[path = "resource/ownership_runtime.rs"]
mod ownership_runtime;
#[path = "resource/pattern_assignment.rs"]
mod pattern_assignment;
#[path = "resource/platform_calls.rs"]
mod platform_calls;
#[path = "resource/propagate_terminator.rs"]
mod propagate_terminator;
#[path = "resource/return_terminator.rs"]
mod return_terminator;
#[path = "resource/shared_helpers.rs"]
mod shared_helpers;
#[path = "resource/support_context.rs"]
mod support_context;
#[path = "resource/support_error.rs"]
mod support_error;
#[path = "resource/try_terminator.rs"]
mod try_terminator;
#[path = "resource/value_access.rs"]
mod value_access;
#[path = "resource/value_expressions.rs"]
mod value_expressions;
#[cfg(test)]
pub use api::generate;
pub(crate) use api::generate_bound;
#[cfg(test)]
pub(crate) use api::generate_verified;
use map_method_support::*;
use method_call_support::*;
use named_call_support::*;
use option_map_helpers::*;
use shared_helpers::*;
use support_context::*;
pub use support_error::support_error;
use value_support::*;

#[derive(Debug, Clone)]
pub struct Error {
    pub function: String,
    pub message: String,
}

type Result<T> = std::result::Result<T, Error>;

include!("resource/external_symbols.rs");

include!("resource/c_type_ownership.rs");

include!("resource/layout_names.rs");
include!("resource/specialized_layouts.rs");
include!("resource/specialized_resource_layouts.rs");
include!("resource/emit_resources.rs");
include!("resource/validate_resource_metadata.rs");
include!("resource/terminator_support.rs");
include!("resource/instruction_support.rs");

struct FunctionEmitter<'a> {
    source: &'a ResourceSsaFunction,
    resource: &'a ResourceSsaFunction,
    functions: &'a HashMap<String, &'a ResourceSsaFunction>,
    symbols: &'a HashMap<String, String>,
    expressions: BTreeMap<ValueId, &'a crate::resource_ir::ResourceValue>,
    emitted: BTreeSet<ValueId>,
    executed_list_mutations: BTreeSet<ValueId>,
    value_slots: HashMap<ValueId, crate::verified_ir::LocalId>,
    owned_values: BTreeSet<ValueId>,
    consumed_owned_values: BTreeSet<ValueId>,
    pending_moves: HashMap<crate::verified_ir::LocalId, Vec<String>>,
    deferred_return_drops: Vec<(crate::verified_ir::LocalId, Type)>,
    deferred_expression_drops: Vec<(ValueId, crate::verified_ir::LocalId, Type)>,
    pending_pattern_reads: Vec<(String, Type)>,
    completed_moves: HashMap<crate::verified_ir::LocalId, usize>,
    remaining_move_events: HashMap<crate::verified_ir::LocalId, usize>,
    for_exits: BTreeMap<u32, Vec<u32>>,
    for_struct_bindings: HashMap<crate::verified_ir::LocalId, u32>,
    next_transfer: usize,
    output: String,
    external_calls: &'a [String],
    external_generics: &'a [crate::resource_ir::ResourceExternalGeneric],
    layouts: &'a [crate::verified_ir::FrontendTypeLayout],
}
