use super::external_method_name;
use super::is_error_type;
use super::is_list_i64;
use super::is_list_string;
use super::is_nominal_owned_type;
use super::is_option_i64;
use super::is_supported_list;
use super::is_supported_option;
use super::is_supported_recursive_list;
use super::is_supported_result;
use super::list_element_type;
use super::option_payload_type;
use super::resource_value_by_id;
use super::result_types;
use super::supported_map_method_call;
use super::BTreeSet;
use super::ParamMode;
use super::ResourceSsaFunction;
use super::Type;

pub(super) fn method_call_support_error(
    resource: &ResourceSsaFunction,
    expression: &crate::resource_ir::ResourceValue,
    auxiliary_lists: &BTreeSet<Type>,
    metadata: &crate::resource_ir::ResourceModuleMetadata,
    known_functions: &BTreeSet<&str>,
) -> Option<String> {
    let crate::resource_ir::ResourceValueOperation::Call {
        callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
        arguments,
        receiver_mode,
        argument_modes,
        expected_argument_types,
    } = &expression.kind
    else {
        return None;
    };
    let Some(receiver) = resource
        .values
        .iter()
        .find(|candidate| candidate.id == *receiver)
    else {
        return Some(format!(
            "método List ValueId {} referencia un receptor inexistente",
            expression.id.0
        ));
    };
    let args_are_i64 = arguments.iter().all(|argument| {
        resource_value_by_id(resource, *argument).is_some_and(|argument| argument.ty == Type::I64)
    });
    let supported = is_list_i64(&receiver.ty)
        && match name.as_str() {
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
            "contains" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.len() == 1
                    && args_are_i64
                    && expression.ty == Type::Bool
            }
            "get" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.len() == 1
                    && args_are_i64
                    && is_option_i64(&expression.ty)
            }
            "clone" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.is_empty()
                    && is_list_i64(&expression.ty)
            }
            "push" | "append" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.len() == 1
                    && args_are_i64
                    && expression.ty == Type::Unit
            }
            "pop" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.is_empty()
                    && is_option_i64(&expression.ty)
            }
            "clear" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
            }
            _ => false,
        };
    let supported_list_string = is_list_string(&receiver.ty)
        && match name.as_str() {
            "get" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.len() == 1
                    && args_are_i64
                    && option_payload_type(&expression.ty) == Some(&Type::String)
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
            "contains" => {
                *receiver_mode == Some(ParamMode::Read)
                    && arguments.len() == 1
                    && resource_value_by_id(resource, arguments[0])
                        .is_some_and(|argument| argument.ty == Type::String)
                    && expression.ty == Type::Bool
            }
            "push" | "append" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.len() == 1
                    && resource_value_by_id(resource, arguments[0])
                        .is_some_and(|argument| argument.ty == Type::String)
                    && expression.ty == Type::Unit
            }
            "pop" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.is_empty()
                    && option_payload_type(&expression.ty) == Some(&Type::String)
            }
            "clear" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
            }
            _ => false,
        };
    let supported_generic_list = is_supported_list(&receiver.ty)
        && (is_supported_recursive_list(&receiver.ty) || auxiliary_lists.contains(&receiver.ty))
        && !is_list_i64(&receiver.ty)
        && !is_list_string(&receiver.ty)
        && match name.as_str() {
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
            "push" | "append" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.len() == 1
                    && resource
                        .values
                        .iter()
                        .find(|candidate| candidate.id == arguments[0])
                        .is_some_and(|argument| {
                            list_element_type(&receiver.ty) == Some(&argument.ty)
                        })
                    && expression.ty == Type::Unit
            }
            "clear" => {
                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
            }
            _ => false,
        };
    let supported_map = supported_map_method_call(
        resource,
        expression,
        receiver,
        name,
        arguments,
        receiver_mode,
    );
    let supported_option = is_supported_option(&receiver.ty)
        && arguments.is_empty()
        && match name.as_str() {
            "is_some" => expression.ty == Type::Bool,
            "is_none" => expression.ty == Type::Bool,
            "unwrap" => option_payload_type(&receiver.ty) == Some(&expression.ty),
            _ => false,
        };
    let supported_result = is_supported_result(&receiver.ty)
        && arguments.is_empty()
        && match name.as_str() {
            "is_ok" | "is_err" => {
                *receiver_mode == Some(ParamMode::Read) && expression.ty == Type::Bool
            }
            "unwrap" => {
                *receiver_mode == Some(ParamMode::Own)
                    && result_types(&receiver.ty).is_some_and(|(ok, _)| ok == &expression.ty)
            }
            _ => false,
        };
    let supported_string_to_int = receiver.ty == Type::String
        && name == "to_int"
        && arguments.is_empty()
        && matches!(result_types(&expression.ty), Some((Type::I64, error)) if is_error_type(error));
    let supported_string_len = receiver.ty == Type::String
        && name == "len"
        && arguments.is_empty()
        && *receiver_mode == Some(ParamMode::Read)
        && expression.ty == Type::I64;
    let supported_net_method = match (&receiver.ty, name.as_str()) {
        (Type::Vega { head, .. }, "accept") if head == "Listener" => {
            *receiver_mode == Some(ParamMode::Mut)
                && arguments.is_empty()
                && matches!(result_types(&expression.ty), Some((Type::Vega { head, .. }, error)) if head == "Conn" && is_error_type(error))
        }
        (Type::Vega { head, .. }, "read_request") if head == "Conn" => {
            *receiver_mode == Some(ParamMode::Mut)
                && arguments.is_empty()
                && matches!(result_types(&expression.ty), Some((Type::Vega { head, .. }, error)) if head == "Request" && is_error_type(error))
        }
        (Type::Vega { head, .. }, "respond") if head == "Conn" => {
            *receiver_mode == Some(ParamMode::Mut)
                && arguments.len() == 2
                && argument_modes.as_slice() == [ParamMode::Read, ParamMode::Read]
                && expected_argument_types.as_slice() == [Type::I64, Type::String]
                && matches!(result_types(&expression.ty), Some((Type::Unit, error)) if is_error_type(error))
        }
        _ => false,
    };
    let external_handle_method = external_method_name(&metadata.external_calls, &receiver.ty, name)
        .is_some()
        && is_nominal_owned_type(&receiver.ty)
        && matches!(
            receiver_mode,
            Some(ParamMode::Read | ParamMode::Mut | ParamMode::Own)
        )
        && match &expression.kind {
            crate::resource_ir::ResourceValueOperation::Call {
                argument_modes,
                expected_argument_types,
                ..
            } => {
                arguments.len() == argument_modes.len()
                    && arguments.len() == expected_argument_types.len()
            }
            _ => false,
        };
    let concrete_method = match &receiver.ty {
        Type::Vega { head, .. } => known_functions.contains(format!("{}.{}", head, name).as_str()),
        _ => false,
    };
    if !supported
        && !supported_list_string
        && !supported_generic_list
        && !supported_map
        && !supported_option
        && !supported_result
        && !supported_string_to_int
        && !supported_string_len
        && !supported_net_method
        && !external_handle_method
        && !concrete_method
    {
        return Some(format!(
            "método C {} no soportado o con firma incompatible (receptor {:?}, símbolos externos {:?})",
            name, receiver.ty, metadata.external_calls
        ));
    }
    None
}
