use super::{
    c_move_symbol, c_owned_drop, is_list_i64, layout_type_resource_type, option_payload_type,
    resource_value_by_id, result_types, type_mangle, ResourceSsaFunction, Type,
};
use crate::verified_ir::ValueId;

pub(super) fn bind_pattern_supported(
    resource: &ResourceSsaFunction,
    concrete_layouts: &[crate::resource_ir::ResourceTypeLayout],
    place: &crate::ownership_cfg::PlacePath,
    local: &crate::verified_ir::LocalId,
) -> bool {
    let root_type = resource
        .locals
        .get(place.local.0 as usize)
        .map(|entry| &entry.1);
    let target_type = resource.locals.get(local.0 as usize).map(|entry| &entry.1);
    let option_match = root_type
        .and_then(option_payload_type)
        .zip(target_type)
        .is_some_and(|(payload, target)| {
            payload == target
                && matches!(
                    place.projections.as_slice(),
                    [crate::ownership_cfg::Projection::VariantField {
                        variant,
                        index: 0
                    }] if variant == "Some"
                )
        });
    let enum_match = root_type.zip(target_type).is_some_and(|(root, target)| {
        let Some(layout_name) = type_mangle(root) else {
            return false;
        };
        let Some(layout) = concrete_layouts
            .iter()
            .find(|layout| layout.name == layout_name)
        else {
            return false;
        };
        let crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } = &layout.kind else {
            return false;
        };
        let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] =
            place.projections.as_slice()
        else {
            return false;
        };
        variants
            .iter()
            .find(|item| item.name == *variant)
            .and_then(|item| item.fields.first())
            .and_then(|field| layout_type_resource_type(&field.ty))
            .as_ref()
            == Some(target)
    });
    option_match
        || enum_match
        || match (
            root_type.and_then(result_types),
            target_type,
            place.projections.as_slice(),
        ) {
            (
                Some((ok, error)),
                Some(target),
                [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }],
            ) => (variant == "Ok" && target == ok) || (variant == "Err" && target == error),
            _ => false,
        }
}

pub(super) fn assign_place_supported(
    resource: &ResourceSsaFunction,
    target: &ValueId,
    value: &ValueId,
) -> bool {
    resource_value_by_id(resource, *target)
        .zip(
            resource
                .values
                .iter()
                .find(|candidate| candidate.id == *value),
        )
        .is_some_and(|(target, value)| {
            if target.ty != value.ty {
                return false;
            }
            match &target.kind {
                crate::resource_ir::ResourceValueOperation::Index { base, index } => {
                    resource_value_by_id(resource, *base).is_some_and(|base| is_list_i64(&base.ty))
                        && resource_value_by_id(resource, *index)
                            .is_some_and(|index| index.ty == Type::I64)
                        && value.ty == Type::I64
                }
                crate::resource_ir::ResourceValueOperation::Field { .. } => {
                    if target.ty.is_resource() {
                        c_owned_drop(&target.ty).is_some() && c_move_symbol(&target.ty).is_some()
                    } else {
                        matches!(target.ty, Type::Bool | Type::I64)
                    }
                }
                _ => false,
            }
        })
}
