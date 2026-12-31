use super::layout_compute_helpers::align_up;
use super::layout_model::VerifiedTypeLayouts;
use super::layout_named_compute::compute_named_type_layout;
use super::target_layout_model::{ComputedLayoutKind, ComputedTypeLayout, TargetDataLayout};
use crate::frontend_model::LayoutType;
pub(crate) fn compute_type_layout_inner(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
    target: &TargetDataLayout,
    stack: &mut Vec<LayoutType>,
    depth: usize,
) -> Result<ComputedTypeLayout, String> {
    if depth > 128 {
        return Err(format!(
            "layout concreto supera el límite de expansión: {ty:?}"
        ));
    }
    if stack.contains(ty) {
        return Err(format!(
            "recursión inline al calcular layout concreto de {ty:?}"
        ));
    }

    let scalar = |size, align| ComputedTypeLayout {
        ty: ty.clone(),
        size,
        align,
        kind: ComputedLayoutKind::Scalar,
    };
    match ty {
        LayoutType::Unit => Ok(scalar(1, 1)),
        LayoutType::Bool | LayoutType::U8 | LayoutType::I8 => Ok(scalar(1, 1)),
        LayoutType::I16 | LayoutType::U16 => Ok(scalar(2, 2)),
        LayoutType::I32 | LayoutType::U32 | LayoutType::F32 | LayoutType::Char => Ok(scalar(4, 4)),
        LayoutType::I64 | LayoutType::U64 | LayoutType::F64 => Ok(scalar(8, 8)),
        LayoutType::String => {
            // runtime.h: const char *ptr; int64_t len; uint8_t heap; tail padding.
            let len_offset = align_up(target.pointer_size, target.usize_align)?;
            let heap_offset = align_up(
                len_offset
                    .checked_add(target.usize_size)
                    .ok_or_else(|| "overflow en String".to_string())?,
                target.bool_align,
            )?;
            let align = target
                .pointer_align
                .max(target.usize_align)
                .max(target.bool_align);
            let size = align_up(
                heap_offset
                    .checked_add(target.bool_size)
                    .ok_or_else(|| "overflow en String".to_string())?,
                align,
            )?;
            Ok(ComputedTypeLayout {
                ty: ty.clone(),
                size,
                align,
                kind: ComputedLayoutKind::String,
            })
        }
        LayoutType::View => Err("no se calcula layout propietario para una vista".into()),
        LayoutType::Parameter(name) => Err(format!(
            "no se puede materializar el layout genérico sin especializar '{name}'"
        )),
        LayoutType::Named { name, args } => {
            compute_named_type_layout(layouts, ty, name, args, target, stack, depth)
        }
    }
}
