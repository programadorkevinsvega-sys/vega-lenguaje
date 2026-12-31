use super::layout_compute_helpers::align_up;
use super::layout_model::VerifiedTypeLayouts;
use super::layout_type_compute::compute_type_layout_inner;
use super::target_layout_model::{
    ComputedFieldLayout, ComputedLayoutKind, ComputedTypeLayout, TargetDataLayout,
};
use crate::frontend_model::LayoutType;
pub(crate) fn compute_map_type_layout(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
    args: &[LayoutType],
    target: &TargetDataLayout,
    stack: &mut Vec<LayoutType>,
    depth: usize,
) -> Result<ComputedTypeLayout, String> {
    if args.len() != 2 {
        return Err("Map necesita exactamente dos argumentos".into());
    }
    // ents*, n, ecap, idx*, icap, len (map_template.h).
    // The backing entry separately stores key, value, hash,
    // key_id, value_id and live; its physical layout is kept
    // explicit so key/value ownership is not abstracted away.
    let pointer = target.pointer_size;
    let word = target.usize_size;
    let header_fields = [
        (pointer, target.pointer_align),
        (word, target.usize_align),
        (word, target.usize_align),
        (pointer, target.pointer_align),
        (word, target.usize_align),
        (word, target.usize_align),
    ];
    let mut header_offset = 0u64;
    let mut header_align = 1u64;
    for (field_size, field_align) in header_fields {
        header_offset = align_up(header_offset, field_align)?;
        header_offset = header_offset
            .checked_add(field_size)
            .ok_or_else(|| "overflow en Map".to_string())?;
        header_align = header_align.max(field_align);
    }

    stack.push(ty.clone());
    let key_layout = compute_type_layout_inner(layouts, &args[0], target, stack, depth + 1)?;
    let value_layout = compute_type_layout_inner(layouts, &args[1], target, stack, depth + 1)?;
    let u64_layout =
        compute_type_layout_inner(layouts, &LayoutType::U64, target, stack, depth + 1)?;
    let bool_layout =
        compute_type_layout_inner(layouts, &LayoutType::Bool, target, stack, depth + 1)?;
    stack.pop();

    let entry_members = [
        ("key", args[0].clone(), key_layout),
        ("value", args[1].clone(), value_layout),
        ("hash", LayoutType::U64, u64_layout.clone()),
        ("key_id", LayoutType::U64, u64_layout.clone()),
        ("value_id", LayoutType::U64, u64_layout),
        ("live", LayoutType::Bool, bool_layout),
    ];
    let mut entry_fields = Vec::with_capacity(entry_members.len());
    let mut entry_offset = 0u64;
    let mut entry_align = 1u64;
    for (field_name, field_ty, field_layout) in entry_members {
        entry_offset = align_up(entry_offset, field_layout.align)?;
        entry_fields.push(ComputedFieldLayout {
            name: field_name.to_string(),
            ty: field_ty,
            offset: entry_offset,
            size: field_layout.size,
            align: field_layout.align,
        });
        entry_offset = entry_offset
            .checked_add(field_layout.size)
            .ok_or_else(|| "overflow en Map entry".to_string())?;
        entry_align = entry_align.max(field_layout.align);
    }
    let entry_size = align_up(entry_offset, entry_align)?;
    Ok(ComputedTypeLayout {
        ty: ty.clone(),
        size: align_up(header_offset, header_align)?,
        align: header_align,
        kind: ComputedLayoutKind::Map {
            entry_fields,
            entry_size,
            entry_align,
        },
    })
}
