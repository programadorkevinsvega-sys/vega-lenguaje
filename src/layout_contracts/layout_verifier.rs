use super::layout_model::VerifiedTypeLayouts;
use super::layout_queries::{compute_type_layout, layout_contains_rust_native_abi};
use super::layout_support::{
    layout_type_is_copy, valid_c_symbol, validate_layout_type, verify_fields,
    verify_no_inline_recursion,
};
use super::target_layout_model::TargetDataLayout;
use crate::frontend_model::{
    DestructorContract, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutType,
};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn verify_type_layouts(
    layouts: &[FrontendTypeLayout],
) -> Result<VerifiedTypeLayouts, Vec<String>> {
    let mut errors = Vec::new();
    let mut by_name = BTreeMap::new();

    for layout in layouts {
        if layout.name.trim().is_empty() {
            errors.push("layout con nombre vacío".to_string());
            continue;
        }
        if by_name
            .insert(layout.name.clone(), layout.clone())
            .is_some()
        {
            errors.push(format!("layout duplicado para '{}'", layout.name));
        }

        let mut generic_names = BTreeSet::new();
        for parameter in &layout.generic_params {
            if parameter.name.trim().is_empty() || !generic_names.insert(parameter.name.clone()) {
                errors.push(format!(
                    "parámetro genérico vacío o duplicado en layout '{}'",
                    layout.name
                ));
            }
            let mut bounds = BTreeSet::new();
            if parameter
                .bounds
                .iter()
                .any(|bound| !bounds.insert(bound.clone()))
            {
                errors.push(format!(
                    "cota genérica duplicada para '{}.{}'",
                    layout.name, parameter.name
                ));
            }
        }

        match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => {
                verify_fields(&layout.name, fields, &generic_names, &mut errors);
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                let mut variant_names = BTreeSet::new();
                for variant in variants {
                    if variant.name.trim().is_empty() || !variant_names.insert(variant.name.clone())
                    {
                        errors.push(format!(
                            "variante vacía o duplicada en enum '{}'",
                            layout.name
                        ));
                    }
                    verify_fields(
                        &format!("{}::{}", layout.name, variant.name),
                        &variant.fields,
                        &generic_names,
                        &mut errors,
                    );
                }
                if variants.is_empty() {
                    errors.push(format!("enum '{}' no tiene variantes", layout.name));
                }
            }
            FrontendTypeLayoutKind::Opaque { destructor } => {
                if !layout.generic_params.is_empty() {
                    errors.push(format!(
                        "tipo opaco '{}' no puede declarar parámetros genéricos",
                        layout.name
                    ));
                }
                match destructor {
                    DestructorContract::C { symbol } if !valid_c_symbol(symbol) => {
                        errors.push(format!(
                            "símbolo destructor C inválido para '{}'",
                            layout.name
                        ));
                    }
                    DestructorContract::RustNative { type_path } if type_path.trim().is_empty() => {
                        errors.push(format!(
                            "ruta de destructor Rust vacía para '{}'",
                            layout.name
                        ));
                    }
                    _ => {}
                }
            }
        }
    }

    for layout in layouts {
        if layout.derives_copy {
            let parameter_bounds = layout
                .generic_params
                .iter()
                .map(|parameter| {
                    (
                        parameter.name.as_str(),
                        parameter.bounds.iter().any(|bound| bound == "Copy"),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            match &layout.kind {
                FrontendTypeLayoutKind::Struct { fields } => {
                    for field in fields {
                        if !layout_type_is_copy(&field.ty, &parameter_bounds, &by_name) {
                            errors.push(format!(
                                "layout '{}': deriva Copy pero el campo '{}' no es Copy",
                                layout.name, field.name
                            ));
                        }
                    }
                }
                FrontendTypeLayoutKind::Enum { variants } => {
                    for variant in variants {
                        for field in &variant.fields {
                            if !layout_type_is_copy(&field.ty, &parameter_bounds, &by_name) {
                                errors.push(format!(
                                    "layout '{}': deriva Copy pero '{}.{}' no es Copy",
                                    layout.name, variant.name, field.name
                                ));
                            }
                        }
                    }
                }
                FrontendTypeLayoutKind::Opaque { .. } => {
                    errors.push(format!(
                        "tipo opaco '{}' no puede derivar Copy",
                        layout.name
                    ));
                }
            }
        }
    }
    for layout in layouts {
        let parameters = layout
            .generic_params
            .iter()
            .map(|p| p.name.clone())
            .collect::<BTreeSet<_>>();
        let mut check = |ty: &LayoutType, where_: &str| {
            validate_layout_type(ty, &parameters, &by_name, where_, &mut errors);
        };
        match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => {
                for field in fields {
                    check(&field.ty, &format!("{}.{}", layout.name, field.name));
                }
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                for variant in variants {
                    for field in &variant.fields {
                        check(
                            &field.ty,
                            &format!("{}::{}.{}", layout.name, variant.name, field.name),
                        );
                    }
                }
            }
            FrontendTypeLayoutKind::Opaque { .. } => {}
        }
    }

    if errors.is_empty() {
        let verified = VerifiedTypeLayouts { layouts: by_name };
        verify_no_inline_recursion(&verified, &mut errors);
        if errors.is_empty() {
            let target = TargetDataLayout::x86_64_sysv();
            for layout in verified
                .layouts
                .values()
                .filter(|layout| layout.generic_params.is_empty())
            {
                let ty = LayoutType::Named {
                    name: layout.name.clone(),
                    args: Vec::new(),
                };
                if layout_contains_rust_native_abi(&verified, &ty) {
                    // rustc, no el perfil C/System V de Vega, es la autoridad
                    // sobre el layout de un tipo Rust nativo.
                    continue;
                }
                if let Err(error) = compute_type_layout(&verified, &ty, &target) {
                    errors.push(format!(
                        "layout '{}' no se puede materializar: {error}",
                        layout.name
                    ));
                }
            }
        }
        if errors.is_empty() {
            Ok(verified)
        } else {
            errors.sort();
            errors.dedup();
            Err(errors)
        }
    } else {
        errors.sort();
        errors.dedup();
        Err(errors)
    }
}
