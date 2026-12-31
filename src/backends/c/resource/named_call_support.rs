use super::is_error_type;
use super::is_list_i64;
use super::is_supported_map;
use super::is_supported_option;
use super::is_supported_result;
use super::layout_type_resource_type;
use super::option_payload_type;
use super::resource_value_by_id;
use super::result_types;
use super::type_mangle;
use super::BTreeSet;
use super::ParamMode;
use super::ResourceSsaFunction;
use super::ResourceSsaModule;
use super::Type;

pub(super) fn named_call_support_error(
    resources: &ResourceSsaModule,
    resource: &ResourceSsaFunction,
    expression: &crate::resource_ir::ResourceValue,
    concrete_layouts: &[crate::resource_ir::ResourceTypeLayout],
    known_functions: &BTreeSet<&str>,
) -> Option<String> {
    let crate::resource_ir::ResourceValueOperation::Call {
        callee: crate::resource_ir::ResourceCallable::Named(name),
        arguments,
        argument_modes,
        expected_argument_types,
        ..
    } = &expression.kind
    else {
        return None;
    };
    let metadata = &resources.metadata;
    let concrete_name = type_mangle(&expression.ty);
    let struct_layout = concrete_layouts.iter().find(|layout| {
        Some(layout.name.as_str()) == concrete_name.as_deref()
            && matches!(&expression.ty, Type::Vega { head, .. } if head == name)
            && matches!(
                layout.kind,
                crate::resource_ir::ResourceTypeLayoutKind::Struct { .. }
            )
    });
    let enum_variant = concrete_layouts.iter().find_map(|layout| {
        (Some(layout.name.as_str()) == concrete_name.as_deref())
            .then(|| match &layout.kind {
                crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } => {
                    variants.iter().find(|variant| variant.name == *name)
                }
                _ => None,
            })
            .flatten()
    });
    let result_constructor =
        matches!(name.as_str(), "Ok" | "Err") && is_supported_result(&expression.ty);
    let option_constructor = name == "Some" && is_supported_option(&expression.ty);
    let standard_to_string = name == "to_string"
        && expression.ty == Type::String
        && arguments.len() == 1
        && resource
            .values
            .iter()
            .find(|candidate| candidate.id == arguments[0])
            .is_some_and(|argument| matches!(argument.ty, Type::String | Type::Bool | Type::I64));
    let standard_fs_call = matches!(
        name.as_str(),
        "fs.exists"
            | "fs.read_to_string"
            | "fs.write"
            | "fs::exists"
            | "fs::read_to_string"
            | "fs::write"
    );
    let standard_net_call = matches!(name.as_str(), "net.listen" | "net::listen")
        && arguments.len() == 2
        && argument_modes.as_slice() == [ParamMode::Read, ParamMode::Read]
        && expected_argument_types.as_slice() == [Type::String, Type::I64]
        && matches!(result_types(&expression.ty), Some((Type::Vega { head, .. }, error)) if head == "Listener" && is_error_type(error));
    let error_constructor = name == "error" && is_error_type(&expression.ty);
    if name != "print"
        && !standard_fs_call
        && !standard_net_call
        && !standard_to_string
        && !error_constructor
        && struct_layout.is_none()
        && enum_variant.is_none()
        && !result_constructor
        && !option_constructor
        && !known_functions.contains(name.as_str())
        && !metadata.external_calls.contains(name)
    {
        return Some(format!(
            "llamada '{}' sin cuerpo Vega, constructor Struct/Result ni contrato externo",
            name
        ));
    }
    if let Some(variant) = enum_variant {
        if variant.fields.len() != arguments.len()
            || variant
                .fields
                .iter()
                .zip(arguments)
                .any(|(field, argument)| {
                    layout_type_resource_type(&field.ty).as_ref()
                        != resource_value_by_id(resource, *argument).map(|value| &value.ty)
                })
        {
            return Some(format!(
                "constructor de enum '{}' no coincide con payload tipado",
                name
            ));
        }
    }
    if result_constructor {
        let Some((ok, error)) = result_types(&expression.ty) else {
            return Some(format!("constructor Result '{}' sin tipos concretos", name));
        };
        let expected = if name == "Ok" { ok } else { error };
        if arguments.len() != 1
            || resource_value_by_id(resource, arguments[0])
                .is_none_or(|argument| &argument.ty != expected)
        {
            return Some(format!(
                "constructor Result::{} no coincide con el payload verificado",
                name
            ));
        }
    }
    if option_constructor {
        let Some(payload) = option_payload_type(&expression.ty) else {
            return Some("constructor Option::Some sin payload concreto".into());
        };
        if arguments.len() != 1
            || resource_value_by_id(resource, arguments[0])
                .is_none_or(|argument| &argument.ty != payload)
        {
            return Some("constructor Option::Some no coincide con el payload verificado".into());
        }
    }
    if let Some(layout) = struct_layout {
        let crate::resource_ir::ResourceTypeLayoutKind::Struct { fields } = &layout.kind else {
            unreachable!()
        };
        if !matches!(
            &expression.ty,
            Type::Vega {
                head,
                ownership: crate::verified_ir::ValueOwnership::Owned,
                ..
            } if head == name
        ) || fields.len() != arguments.len()
            || fields.iter().zip(arguments).any(|(field, argument)| {
                layout_type_resource_type(&field.ty).as_ref()
                    != resource_value_by_id(resource, *argument).map(|value| &value.ty)
            })
        {
            return Some(format!(
                "constructor Struct '{}' no coincide con su layout tipado",
                name
            ));
        }
    }
    if metadata.external_calls.contains(name)
        && arguments.iter().any(|argument| {
            resource_value_by_id(resource, *argument)
                .is_some_and(|argument| is_list_i64(&argument.ty) || is_supported_map(&argument.ty))
        })
    {
        return Some(format!(
            "List[Int] y Map[Int, Int] no se cruzan por llamadas externas C en '{}'",
            name
        ));
    }
    None
}
