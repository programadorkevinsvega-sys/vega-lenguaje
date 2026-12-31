use super::layout_compute_helpers::{align_up, layout_fields};
use super::layout_map_compute::compute_map_type_layout;
use super::layout_model::VerifiedTypeLayouts;
use super::layout_type_compute::compute_type_layout_inner;
use super::target_layout_model::{
    ComputedLayoutKind, ComputedTypeLayout, ComputedVariantLayout, TargetDataLayout,
};
use crate::frontend_model::{DestructorContract, FrontendTypeLayoutKind, LayoutType};
use std::collections::BTreeMap;
pub(crate) fn compute_named_type_layout(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
    name: &str,
    args: &[LayoutType],
    target: &TargetDataLayout,
    stack: &mut Vec<LayoutType>,
    depth: usize,
) -> Result<ComputedTypeLayout, String> {
    match name {
        "Future" => {
            return Err("Future no tiene layout físico hasta bajar su state machine async".into());
        }
        "String" => {
            return compute_type_layout_inner(
                layouts,
                &LayoutType::String,
                target,
                stack,
                depth + 1,
            );
        }
        "Error" => {
            let string_layout =
                compute_type_layout_inner(layouts, &LayoutType::String, target, stack, depth + 1)?;
            return Ok(ComputedTypeLayout {
                ty: ty.clone(),
                size: string_layout.size,
                align: string_layout.align,
                kind: ComputedLayoutKind::Error,
            });
        }
        "Listener" | "Conn" => {
            return Ok(ComputedTypeLayout {
                ty: ty.clone(),
                size: target.file_descriptor_size,
                align: target.file_descriptor_align,
                kind: ComputedLayoutKind::BuiltinHandle,
            });
        }
        "List" => {
            if args.len() != 1 {
                return Err("List necesita exactamente un argumento".into());
            }
            // ptr, len, cap, ids; cada slot conserva la identidad
            // dinámica del elemento además de su valor.
            let fields = [
                (target.pointer_size, target.pointer_align),
                (target.usize_size, target.usize_align),
                (target.usize_size, target.usize_align),
                (target.pointer_size, target.pointer_align),
            ];
            let mut offset = 0u64;
            let mut aggregate_align = 1u64;
            for (field_size, field_align) in fields {
                offset = align_up(offset, field_align)?;
                offset = offset
                    .checked_add(field_size)
                    .ok_or_else(|| "overflow en List".to_string())?;
                aggregate_align = aggregate_align.max(field_align);
            }
            let size = align_up(offset, aggregate_align)?;
            return Ok(ComputedTypeLayout {
                ty: ty.clone(),
                size,
                align: aggregate_align,
                kind: ComputedLayoutKind::List,
            });
        }
        "Map" => return compute_map_type_layout(layouts, ty, args, target, stack, depth),
        "Option" => {
            if args.len() != 1 {
                return Err("Option necesita exactamente un argumento".into());
            }
            stack.push(ty.clone());
            let payload = compute_type_layout_inner(layouts, &args[0], target, stack, depth + 1)?;
            stack.pop();
            let payload_offset = align_up(target.bool_size, payload.align)?;
            let align = target.bool_align.max(payload.align);
            let size = align_up(
                payload_offset
                    .checked_add(payload.size)
                    .ok_or_else(|| "overflow en Option".to_string())?,
                align,
            )?;
            return Ok(ComputedTypeLayout {
                ty: ty.clone(),
                size,
                align,
                kind: ComputedLayoutKind::Option {
                    tag_offset: 0,
                    payload_offset,
                },
            });
        }
        "Result" => {
            if args.len() != 2 {
                return Err("Result necesita exactamente dos argumentos".into());
            }
            stack.push(ty.clone());
            let ok = compute_type_layout_inner(layouts, &args[0], target, stack, depth + 1)?;
            let error = compute_type_layout_inner(layouts, &args[1], target, stack, depth + 1)?;
            stack.pop();
            let union_size = ok.size.max(error.size);
            let union_align = ok.align.max(error.align);
            let payload_offset = align_up(target.bool_size, union_align)?;
            let align = target.bool_align.max(union_align);
            let size = align_up(
                payload_offset
                    .checked_add(union_size)
                    .ok_or_else(|| "overflow en Result".to_string())?,
                align,
            )?;
            return Ok(ComputedTypeLayout {
                ty: ty.clone(),
                size,
                align,
                kind: ComputedLayoutKind::Result {
                    tag_offset: 0,
                    payload_offset,
                },
            });
        }
        _ => {}
    }

    let Some(layout) = layouts.get(name) else {
        return Err(format!("no existe layout para '{name}'"));
    };
    if args.len() != layout.generic_params.len() {
        return Err(format!(
            "layout '{}': se esperaban {} argumentos y llegaron {}",
            name,
            layout.generic_params.len(),
            args.len()
        ));
    }
    let substitutions = layout
        .generic_params
        .iter()
        .zip(args.iter())
        .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
        .collect::<BTreeMap<_, _>>();
    stack.push(ty.clone());
    let computed = match &layout.kind {
        FrontendTypeLayoutKind::Opaque {
            destructor: DestructorContract::C { .. },
        } => ComputedTypeLayout {
            ty: ty.clone(),
            size: target.pointer_size,
            align: target.pointer_align,
            kind: ComputedLayoutKind::Opaque,
        },
        FrontendTypeLayoutKind::Opaque {
            destructor: DestructorContract::RustNative { .. },
        } => {
            return Err(format!(
                "el tipo opaco Rust '{}' no tiene layout C materializable",
                name
            ))
        }
        FrontendTypeLayoutKind::Struct { fields } => {
            let (fields, size, align) =
                layout_fields(layouts, fields, &substitutions, target, stack, depth)?;
            ComputedTypeLayout {
                ty: ty.clone(),
                size,
                align,
                kind: ComputedLayoutKind::Struct { fields },
            }
        }
        FrontendTypeLayoutKind::Enum { variants } => {
            let mut computed_variants = Vec::with_capacity(variants.len());
            let mut union_size = 0u64;
            let mut union_align = 1u64;
            for variant in variants {
                let (fields, size, align) = layout_fields(
                    layouts,
                    &variant.fields,
                    &substitutions,
                    target,
                    stack,
                    depth,
                )?;
                union_size = union_size.max(size);
                union_align = union_align.max(align);
                computed_variants.push(ComputedVariantLayout {
                    name: variant.name.clone(),
                    fields,
                    size,
                    align,
                });
            }
            let has_payload = variants.iter().any(|variant| !variant.fields.is_empty());
            let payload_offset = if has_payload {
                Some(align_up(target.enum_tag_size, union_align)?)
            } else {
                None
            };
            let align = target
                .enum_tag_align
                .max(if has_payload { union_align } else { 1 });
            let unpadded_size = match payload_offset {
                Some(offset) => offset
                    .checked_add(union_size)
                    .ok_or_else(|| "overflow en enum".to_string())?,
                None => target.enum_tag_size,
            };
            ComputedTypeLayout {
                ty: ty.clone(),
                size: align_up(unpadded_size, align)?,
                align,
                kind: ComputedLayoutKind::Enum {
                    tag_offset: 0,
                    payload_offset,
                    variants: computed_variants,
                },
            }
        }
    };
    stack.pop();
    Ok(computed)
}
