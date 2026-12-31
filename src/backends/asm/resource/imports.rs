pub(super) use crate::ownership_cfg::OwnershipTerminator;
pub(super) use crate::resource_ir::{
    AllocationId, ResourceInstruction, ResourceInstructionKind, ResourceSsaFunction,
};
pub(super) use crate::verified_ir::{
    FrontendBinaryOp, LayoutType, LocalId, ParamMode, Type, ValueId,
};
pub(super) use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(super) use super::capability_inventory::validate_asm_capability_inventory;
pub(super) use super::frame_support::owner_kind;
pub(super) use super::frame_support::Frame;
pub(super) use super::layout_helpers::{
    clone_runtime_name, drop_body_for_layout, drop_runtime_name, is_nominal_struct_type,
    is_owner_type, is_supported_struct_type, layout_words, list_runtime_name, map_runtime_name,
    record_bytes, record_words, struct_field_offset, struct_fields_for_type, type_from_layout,
};
pub(super) use super::resource_type_support::{
    collect_runtime_types, frame_width, is_cloneable_map_type, is_error_type,
    is_supported_list_type, is_supported_map_type, is_supported_option_type,
    is_supported_result_type, layout_type, list_type_for, option_payload_type,
    result_payload_words, result_types,
};
pub(super) use super::runtime::{
    list_runtime_for, map_i64_projection_runtime, map_i64_runtime, map_runtime_for, string_runtime,
    struct_drop_runtime_for,
};
pub(super) use super::type_helpers::{
    is_list_i64, is_list_type, is_map_i64_i64, is_map_type, list_element_type, map_types,
    type_suffix,
};
pub(super) use super::{
    fail, field, FunctionEmitter, Literal, LIST_I64_ACTIVE, LIST_I64_CAP, LIST_I64_LEN,
    LIST_I64_WORDS, MAP_I64_ACTIVE, MAP_I64_LEN, MAP_I64_WORDS, STRING_ACTIVE, STRING_HEAP,
    STRING_LEN, STRING_OWNER_FUNCTION, STRING_OWNER_INDEX, STRING_OWNER_KIND, STRING_PTR,
    STRING_WORDS, STRUCT_HEADER_WORDS,
};
