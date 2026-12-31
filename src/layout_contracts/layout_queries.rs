use super::layout_model::VerifiedTypeLayouts;
use super::layout_type_compute::compute_type_layout_inner;
use super::target_layout_model::{ComputedTypeLayout, TargetDataLayout};
use crate::frontend_model::{DestructorContract, FrontendTypeLayoutKind, LayoutType};
use std::collections::BTreeSet;
pub(crate) fn compute_type_layout(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
    target: &TargetDataLayout,
) -> Result<ComputedTypeLayout, String> {
    target.verify()?;
    if layout_contains_deferred_async(layouts, ty) {
        return Err(format!(
            "el layout de {:?} depende de Future y se difiere al lowering de la state machine async",
            ty
        ));
    }
    if layout_contains_rust_native_abi(layouts, ty) {
        return Err(format!(
            "el layout de {:?} pertenece a Rust nativo y debe resolverlo rustc; no se materializa como ABI C/ASM",
            ty
        ));
    }
    compute_type_layout_inner(layouts, ty, target, &mut Vec::new(), 0)
}

pub(crate) fn layout_contains_deferred_async(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
) -> bool {
    fn visit(
        layouts: &VerifiedTypeLayouts,
        ty: &LayoutType,
        seen: &mut BTreeSet<LayoutType>,
        depth: usize,
    ) -> bool {
        if depth > 128 || !seen.insert(ty.clone()) {
            return false;
        }
        match ty {
            LayoutType::Named { name, args: _ } if name == "Future" => true,
            LayoutType::Named { name, args } => {
                if args.iter().any(|arg| visit(layouts, arg, seen, depth + 1)) {
                    return true;
                }
                match name.as_str() {
                    "List" | "Map" | "Option" | "Result" => false,
                    _ => {
                        let Some(layout) = layouts.get(name) else {
                            return false;
                        };
                        match &layout.kind {
                            FrontendTypeLayoutKind::Struct { fields } => fields
                                .iter()
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Enum { variants } => variants
                                .iter()
                                .flat_map(|variant| variant.fields.iter())
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Opaque { .. } => false,
                        }
                    }
                }
            }
            LayoutType::Unit
            | LayoutType::Bool
            | LayoutType::I8
            | LayoutType::I16
            | LayoutType::I32
            | LayoutType::I64
            | LayoutType::U8
            | LayoutType::U16
            | LayoutType::U32
            | LayoutType::U64
            | LayoutType::F32
            | LayoutType::F64
            | LayoutType::Char
            | LayoutType::String
            | LayoutType::Parameter(_)
            | LayoutType::View => false,
        }
    }
    visit(layouts, ty, &mut BTreeSet::new(), 0)
}

pub(crate) fn layout_contains_rust_native_abi(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
) -> bool {
    fn visit(
        layouts: &VerifiedTypeLayouts,
        ty: &LayoutType,
        seen: &mut BTreeSet<LayoutType>,
        depth: usize,
    ) -> bool {
        if depth > 128 || !seen.insert(ty.clone()) {
            return false;
        }
        match ty {
            LayoutType::Named { name, args } => {
                if args.iter().any(|arg| visit(layouts, arg, seen, depth + 1)) {
                    return true;
                }
                match name.as_str() {
                    "List" | "Map" | "Option" | "Result" => false,
                    _ => {
                        let Some(layout) = layouts.get(name) else {
                            return false;
                        };
                        match &layout.kind {
                            FrontendTypeLayoutKind::Opaque {
                                destructor: DestructorContract::RustNative { .. },
                            } => true,
                            FrontendTypeLayoutKind::Struct { fields } => fields
                                .iter()
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Enum { variants } => variants
                                .iter()
                                .flat_map(|variant| variant.fields.iter())
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Opaque { .. } => false,
                        }
                    }
                }
            }
            LayoutType::Unit
            | LayoutType::Bool
            | LayoutType::I8
            | LayoutType::I16
            | LayoutType::I32
            | LayoutType::I64
            | LayoutType::U8
            | LayoutType::U16
            | LayoutType::U32
            | LayoutType::U64
            | LayoutType::F32
            | LayoutType::F64
            | LayoutType::Char
            | LayoutType::String
            | LayoutType::Parameter(_)
            | LayoutType::View => false,
        }
    }
    visit(layouts, ty, &mut BTreeSet::new(), 0)
}
