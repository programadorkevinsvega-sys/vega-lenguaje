//! Backend C directo para el subconjunto verificado de Resource SSA.
//! No recibe AST ni reconstruye decisiones de ownership.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::resource_ir::{
    ResourceInstruction, ResourceInstructionKind, ResourceSsaFunction, ResourceSsaModule,
};
#[cfg(test)]
use crate::verified_ir::FrontendModule;
use crate::verified_ir::{FrontendBinaryOp, ParamMode, Type, ValueId};

const MAP_TEMPLATE: &str = include_str!("../../map_template.h");

#[path = "resource/type_support.rs"]
mod type_support;
use type_support::{
    is_cloneable_map, is_error_type, is_list_i64, is_list_string, is_nominal_owned_type,
    is_option_i64, is_supported_list, is_supported_map, is_supported_option,
    is_supported_recursive_list, is_supported_result, list_element_type,
    list_elements_have_verified_struct_layout, list_storage_type, list_view_type, map_key_type,
    map_mangle, map_storage_type, map_types, map_value_type, option_payload_type, option_type_name,
    option_type_name_for, owned_list_type, owned_map_type, result_types, supported_map_value,
    supports_map_option_value, type_mangle,
};
#[path = "resource/layout_declarations.rs"]
mod layout_declarations;
#[path = "resource/value_support.rs"]
mod value_support;
use layout_declarations::{emit_opaque_layouts, layout_type_resource_type};
#[path = "resource/layout_drop.rs"]
mod layout_drop;
use layout_drop::emit_layout_drop_glue;
#[path = "resource/runtime_helpers.rs"]
mod runtime_helpers;
use runtime_helpers::{emit_external_prototypes, emit_net_runtime_helpers, emit_result_helpers};
#[path = "resource/list_helpers.rs"]
mod list_helpers;
use list_helpers::{
    emit_list_helpers_for_type, emit_owned_list_instance, list_storage_type_for_element,
    map_value_clone, map_value_drop,
};
#[path = "resource/allocation_instructions.rs"]
mod allocation_instructions;
#[path = "resource/api.rs"]
mod api;
#[path = "resource/binary_expression.rs"]
mod binary_expression;
#[path = "resource/c_type_ownership.rs"]
mod c_type_ownership;
#[path = "resource/call_expression.rs"]
mod call_expression;
#[path = "resource/direct_call.rs"]
mod direct_call;
#[path = "resource/emit_resources.rs"]
mod emit_resources;
#[path = "resource/expression_dispatch.rs"]
mod expression_dispatch;
#[path = "resource/external_call.rs"]
mod external_call;
#[path = "resource/external_symbols.rs"]
mod external_symbols;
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
#[path = "resource/instruction_support.rs"]
mod instruction_support;
#[path = "resource/instruction_support_collections.rs"]
mod instruction_support_collections;
#[path = "resource/instruction_support_patterns.rs"]
mod instruction_support_patterns;
#[path = "resource/layout_names.rs"]
mod layout_names;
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
#[path = "resource/specialized_layouts.rs"]
mod specialized_layouts;
#[path = "resource/specialized_resource_layouts.rs"]
mod specialized_resource_layouts;
#[path = "resource/support_context.rs"]
mod support_context;
#[path = "resource/support_error.rs"]
mod support_error;
#[path = "resource/terminator_support.rs"]
mod terminator_support;
#[path = "resource/try_terminator.rs"]
mod try_terminator;
#[path = "resource/validate_resource_metadata.rs"]
mod validate_resource_metadata;
#[path = "resource/value_access.rs"]
mod value_access;
#[path = "resource/value_expressions.rs"]
mod value_expressions;
#[cfg(test)]
pub(crate) use api::generate;
pub(crate) use api::generate_bound;
#[cfg(test)]
pub(crate) use api::generate_verified;
use c_type_ownership::{
    c_has_active_state, c_move_symbol, c_owned_drop, c_owned_type, external_abi_type,
    is_scalar_resource_type,
};
use emit_resources::emit_resources;
use external_symbols::{
    c_bytes, err, external_generic_symbol, external_method_name, external_symbol, ident, owner_kind,
};
use instruction_support::resource_instruction_error;
use layout_names::{layout_drop_name, layout_move_name, layout_type_c, layout_type_ffi_c};
use map_method_support::supported_map_method_call;
use method_call_support::method_call_support_error;
use named_call_support::named_call_support_error;
use option_map_helpers::emit_map_helpers;
use shared_helpers::{
    collect_concrete_types, is_external_layout_name, is_external_record_type, local_name,
    resource_layout_to_frontend, resource_value_by_id, ssa_name, substitute_layout_type,
    type_to_layout,
};
use specialized_layouts::specialized_layouts;
use specialized_resource_layouts::specialized_resource_layouts;
use support_context::{
    auxiliary_list_types, known_resource_function_names, resource_layout_name_sets,
};
pub(crate) use support_error::support_error;
use terminator_support::resource_terminator_error;
use validate_resource_metadata::validate_resource_metadata;
use value_support::resource_value_support_error;

#[derive(Debug, Clone)]
pub(crate) struct Error {
    pub(crate) function: String,
    pub(crate) message: String,
}

type Result<T> = std::result::Result<T, Error>;

struct FunctionEmitter<'a> {
    source: &'a ResourceSsaFunction,
    resource: &'a ResourceSsaFunction,
    functions: &'a HashMap<String, &'a ResourceSsaFunction>,
    symbols: &'a HashMap<String, String>,
    expressions: BTreeMap<ValueId, &'a crate::resource_ir::ResourceValue>,
    emitted: BTreeSet<ValueId>,
    executed_list_mutations: BTreeSet<ValueId>,
    value_slots: HashMap<ValueId, crate::verified_ir::LocalId>,
    value_dependents: Vec<Vec<ValueId>>,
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
