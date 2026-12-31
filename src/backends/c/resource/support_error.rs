use super::auxiliary_list_types;
use super::is_error_type;
use super::is_list_string;
use super::is_nominal_owned_type;
use super::is_supported_list;
use super::is_supported_map;
use super::is_supported_option;
use super::is_supported_recursive_list;
use super::is_supported_result;
use super::known_resource_function_names;
use super::list_elements_have_verified_struct_layout;
use super::method_call_support_error;
use super::named_call_support_error;
use super::resource_instruction_error;
use super::resource_layout_name_sets;
use super::resource_terminator_error;
use super::resource_value_support_error;
use super::validate_resource_metadata;
use super::ParamMode;
use super::ResourceSsaModule;
use super::Type;

/// Selects the AST-free emitter only when every declaration, expression,
/// terminator and Resource SSA instruction belongs to the implemented subset.
/// This is a capability predicate, not permission to fall back to AST codegen.
pub(crate) fn support_error(resources: &ResourceSsaModule) -> Option<String> {
    use crate::verified_ir::ValueOwnership;
    let metadata = &resources.metadata;
    let concrete_layouts = match validate_resource_metadata(resources) {
        Ok(layouts) => layouts,
        Err(reason) => return Some(reason),
    };
    let auxiliary_lists = auxiliary_list_types(resources);
    let (opaque_names, struct_names) = resource_layout_name_sets(metadata);
    let allowed_type = |ty: &Type| match ty {
        Type::String | Type::Bool | Type::I64 | Type::Unit => true,
        Type::Resource(name) => opaque_names.contains(name.as_str()),
        Type::Vega {
            head,
            args,
            ownership,
        } => {
            (*ownership == ValueOwnership::Owned
                && head == "List"
                && args.as_slice() == [Type::I64])
                || is_supported_option(ty)
                || is_supported_result(ty)
                || is_error_type(ty)
                || is_supported_map(ty)
                || is_list_string(ty)
                || (is_supported_recursive_list(ty)
                    && list_elements_have_verified_struct_layout(ty, &struct_names))
                || (is_supported_list(ty) && auxiliary_lists.contains(ty))
                || (is_nominal_owned_type(ty)
                    && *ownership == ValueOwnership::Owned
                    && (opaque_names.contains(head.as_str())
                        || matches!(head.as_str(), "Listener" | "Conn")))
        }
        _ => false,
    };
    let map_rejection = |ty: &Type| match ty {
        Type::Vega { head, args, .. } if head == "Map" && !is_supported_map(ty) => Some(
            if args
                .first()
                .is_some_and(|key| *key != Type::I64 && *key != Type::String)
            {
                format!(
                    "Map key type {:?} has no verified Hash/Eq implementation in Resource SSA C",
                    args.first()
                )
            } else {
                format!(
                    "Map value type {:?} has no verified Resource SSA C lowering",
                    args.get(1)
                )
            },
        ),
        _ => None,
    };
    let known_functions = known_resource_function_names(resources);
    for resource in &resources.functions {
        if let Some((_, ty, _)) = resource
            .locals
            .iter()
            .find(|(_, ty, _)| map_rejection(ty).is_some())
        {
            return map_rejection(ty);
        }
        if let Some(reason) = map_rejection(&resource.owner_model.return_type) {
            return Some(reason);
        }
        if resource
            .locals
            .iter()
            .any(|(_, ty, mode)| is_supported_map(ty) && *mode == Some(ParamMode::Mut))
        {
            return Some("parámetros Map mut no tienen lowering C".into());
        }
        if !allowed_type(&resource.owner_model.return_type) {
            return Some(format!(
                "retorno no soportado en '{}': {:?}",
                resource.name, resource.owner_model.return_type
            ));
        }
        if let Some((local, ty, _)) = resource.locals.iter().find(|(_, ty, _)| !allowed_type(ty)) {
            return Some(format!(
                "local {} de '{}' tiene tipo no soportado: {:?}",
                local.0, resource.name, ty
            ));
        }
        for expression in &resource.values {
            if !allowed_type(&expression.ty) {
                return Some(format!(
                    "ValueId {} de '{}' tiene tipo no soportado: {:?}",
                    expression.id.0, resource.name, expression.ty
                ));
            }
            let reason = match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Named(_),
                    ..
                } => named_call_support_error(
                    resources,
                    resource,
                    expression,
                    &concrete_layouts,
                    &known_functions,
                ),
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Method { .. },
                    ..
                } => method_call_support_error(
                    resource,
                    expression,
                    &auxiliary_lists,
                    metadata,
                    &known_functions,
                ),
                _ => {
                    resource_value_support_error(resources, resource, expression, &concrete_layouts)
                }
            };
            if let Some(reason) = reason {
                return Some(reason);
            }
        }
        for block in &resource.blocks {
            if let Some(reason) =
                resource_terminator_error(resource, block, &concrete_layouts, metadata)
            {
                return Some(reason);
            }
            for instruction in &block.instructions {
                if let Some(reason) =
                    resource_instruction_error(resource, instruction, &concrete_layouts)
                {
                    return Some(reason);
                }
            }
        }
    }
    None
}
