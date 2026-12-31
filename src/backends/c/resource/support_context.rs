use super::is_supported_list;
use super::is_supported_map;
use super::list_element_type;
use super::map_types;
use super::BTreeSet;
use super::ResourceSsaModule;
use super::Type;

pub(super) fn auxiliary_list_types(resources: &ResourceSsaModule) -> BTreeSet<Type> {
    pub(super) fn collect_map_lists(ty: &Type, output: &mut BTreeSet<Type>) {
        if let Some((key, value)) = map_types(ty) {
            collect_map_lists(key, output);
            collect_map_lists(value, output);
        } else if let Some(element) = list_element_type(ty) {
            if is_supported_list(ty) {
                output.insert(ty.clone());
            }
            collect_map_lists(element, output);
        }
    }

    let mut auxiliary_lists = BTreeSet::new();
    for function in &resources.functions {
        for expression in &function.values {
            if is_supported_map(&expression.ty) {
                collect_map_lists(&expression.ty, &mut auxiliary_lists);
            }
            if let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                ..
            } = &expression.kind
            {
                if matches!(name.as_str(), "keys" | "values")
                    && function.values.iter().any(|receiver_value| {
                        receiver_value.id == *receiver && is_supported_map(&receiver_value.ty)
                    })
                    && is_supported_list(&expression.ty)
                {
                    auxiliary_lists.insert(expression.ty.clone());
                    collect_map_lists(&expression.ty, &mut auxiliary_lists);
                }
            }
        }
        for (_, ty, _) in &function.locals {
            if is_supported_map(ty) {
                collect_map_lists(ty, &mut auxiliary_lists);
            }
        }
        if is_supported_map(&function.return_type) {
            collect_map_lists(&function.return_type, &mut auxiliary_lists);
        }
    }
    auxiliary_lists
}

pub(super) fn resource_layout_name_sets(
    metadata: &crate::resource_ir::ResourceModuleMetadata,
) -> (BTreeSet<&str>, BTreeSet<String>) {
    let opaque_names = metadata
        .layouts
        .iter()
        .map(|layout| layout.name.as_str())
        .collect::<BTreeSet<_>>();
    let struct_names = metadata
        .layouts
        .iter()
        .filter(|layout| {
            matches!(
                &layout.kind,
                crate::resource_ir::ResourceTypeLayoutKind::Struct { .. }
            )
        })
        .map(|layout| layout.name.clone())
        .collect::<BTreeSet<_>>();
    (opaque_names, struct_names)
}

pub(super) fn known_resource_function_names(resources: &ResourceSsaModule) -> BTreeSet<&str> {
    resources
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect()
}
