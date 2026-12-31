use super::is_list_i64;
use super::is_list_string;
use super::is_supported_list;
use super::is_supported_map;
use super::is_supported_option;
use super::list_element_type;
use super::map_key_type;
use super::map_value_type;
use super::option_payload_type;
use super::resource_value_by_id;
use super::supports_map_option_value;
use super::ParamMode;
use super::ResourceSsaFunction;
use super::Type;
use super::ValueId;

pub(super) fn supported_map_method_call(
    resource: &ResourceSsaFunction,
    expression: &crate::resource_ir::ResourceValue,
    receiver: &crate::resource_ir::ResourceValue,
    name: &str,
    arguments: &[ValueId],
    receiver_mode: &Option<ParamMode>,
) -> bool {
    let map_key = map_key_type(&receiver.ty);
    let args_match_map_key = arguments.len() == 1
        && map_key.is_some_and(|key| {
            resource_value_by_id(resource, arguments[0]).is_some_and(|argument| &argument.ty == key)
        });
    is_supported_map(&receiver.ty)
        && match name {
            "clone" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.is_empty()
                    && expression.ty == receiver.ty
            }
            "get" => {
                *receiver_mode == Some(ParamMode::Read)
                    && args_match_map_key
                    && option_payload_type(&expression.ty) == map_value_type(&receiver.ty)
                    && map_value_type(&receiver.ty).is_some_and(supports_map_option_value)
                    && is_supported_option(&expression.ty)
            }
            "contains_key" => {
                *receiver_mode == Some(ParamMode::Read)
                    && args_match_map_key
                    && expression.ty == Type::Bool
            }
            "keys" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.is_empty()
                    && if map_key == Some(&Type::String) {
                        is_list_string(&expression.ty)
                    } else {
                        is_list_i64(&expression.ty)
                    }
            }
            "values" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.is_empty()
                    && list_element_type(&expression.ty) == map_value_type(&receiver.ty)
                    && is_supported_list(&expression.ty)
            }
            "len" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.is_empty()
                    && expression.ty == Type::I64
            }
            "is_empty" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.is_empty()
                    && expression.ty == Type::Bool
            }
            "insert" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.len() == 2
                    && map_key.is_some_and(|key| {
                        resource_value_by_id(resource, arguments[0])
                            .is_some_and(|argument| &argument.ty == key)
                    })
                    && resource
                        .values
                        .iter()
                        .find(|candidate| candidate.id == arguments[1])
                        .is_some_and(|argument| map_value_type(&receiver.ty) == Some(&argument.ty))
                    && expression.ty == Type::Unit
            }
            "remove" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && args_match_map_key
                    && option_payload_type(&expression.ty) == map_value_type(&receiver.ty)
                    && map_value_type(&receiver.ty).is_some_and(supports_map_option_value)
                    && is_supported_option(&expression.ty)
            }
            "clear" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
            }
            _ => false,
        }
}
