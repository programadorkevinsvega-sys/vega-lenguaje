use super::layout_model::VerifiedTypeLayouts;
use super::layout_support::substitute;
use super::layout_type_compute::compute_type_layout_inner;
use super::target_layout_model::{ComputedFieldLayout, TargetDataLayout};
use crate::frontend_model::{LayoutField, LayoutType};
use std::collections::BTreeMap;
pub(crate) fn align_up(value: u64, align: u64) -> Result<u64, String> {
    if align == 0 || !align.is_power_of_two() {
        return Err(format!("alineación inválida {align}"));
    }
    let mask = align - 1;
    value
        .checked_add(mask)
        .map(|value| value & !mask)
        .ok_or_else(|| "overflow al alinear un layout".to_string())
}

pub(crate) fn layout_fields(
    layouts: &VerifiedTypeLayouts,
    fields: &[LayoutField],
    substitutions: &BTreeMap<String, LayoutType>,
    target: &TargetDataLayout,
    stack: &mut Vec<LayoutType>,
    depth: usize,
) -> Result<(Vec<ComputedFieldLayout>, u64, u64), String> {
    let mut computed = Vec::with_capacity(fields.len());
    let mut offset = 0u64;
    let mut aggregate_align = 1u64;
    for field in fields {
        let field_ty = substitute(&field.ty, substitutions);
        let field_layout = compute_type_layout_inner(layouts, &field_ty, target, stack, depth + 1)?;
        offset = align_up(offset, field_layout.align)?;
        computed.push(ComputedFieldLayout {
            name: field.name.clone(),
            ty: field_ty,
            offset,
            size: field_layout.size,
            align: field_layout.align,
        });
        offset = offset
            .checked_add(field_layout.size)
            .ok_or_else(|| "overflow en el tamaño de un campo".to_string())?;
        aggregate_align = aggregate_align.max(field_layout.align);
    }
    if fields.is_empty() {
        // El backend C v0 materializa structs vacíos con un byte de relleno.
        return Ok((computed, 1, 1));
    }
    Ok((
        computed,
        align_up(offset, aggregate_align)?,
        aggregate_align,
    ))
}
