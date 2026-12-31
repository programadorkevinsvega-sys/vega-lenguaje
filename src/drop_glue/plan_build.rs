use super::layout_model::VerifiedTypeLayouts;
use super::layout_queries::{
    compute_type_layout, layout_contains_deferred_async, layout_contains_rust_native_abi,
};
use super::layout_support::substitute;
use super::layout_verifier::verify_type_layouts;
use super::plan_model::{DropFieldCall, DropGlueBody, DropGluePlan};
use super::plan_verifier::verify_drop_glue_plans;
use super::target_layout_model::{ComputedTypeLayout, TargetDataLayout};
#[cfg(test)]
use crate::frontend_model::FrontendModule;
use crate::frontend_model::{FrontendTypeLayout, FrontendTypeLayoutKind, LayoutType};
pub(crate) use crate::layout_contracts::layout_type_from_ir_type;
use std::collections::{BTreeMap, BTreeSet};
pub(crate) fn compute_layout_for_ir_type(
    layouts: &VerifiedTypeLayouts,
    ty: &crate::frontend_model::Type,
    target: &TargetDataLayout,
) -> Result<ComputedTypeLayout, String> {
    let layout_type = layout_type_from_ir_type(ty)?;
    compute_type_layout(layouts, &layout_type, target)
}

pub(crate) fn build_drop_glue_for_type(
    layouts: &VerifiedTypeLayouts,
    ty: &crate::frontend_model::Type,
) -> Result<Option<DropGluePlan>, Vec<String>> {
    let root = layout_type_from_ir_type(ty).map_err(|message| vec![message])?;
    DropGluePlan::build(layouts, root)
}

/// Builds concrete recursive Drop plans for every owner that survives
/// monomorphization in a frontend module. This is the bridge from the
/// compiler's concrete local/parameter types to verified layouts and plans;
/// backend-specific emission still has to consume the returned plans.
#[cfg(test)]
pub(crate) fn build_module_drop_plans(
    module: &FrontendModule,
    target: &TargetDataLayout,
) -> Result<BTreeMap<LayoutType, DropGluePlan>, Vec<String>> {
    let verified_layouts = verify_type_layouts(&module.layouts)?;
    let mut roots = BTreeSet::new();
    for function in &module.functions {
        let mut types = Vec::new();
        types.push(&function.return_type);
        types.extend(function.locals.iter().map(|local| &local.ty));
        types.extend(function.expressions.iter().map(|expression| &expression.ty));

        for ty in types {
            if !ty.is_resource() {
                continue;
            }
            let root = layout_type_from_ir_type(ty).map_err(|message| {
                vec![format!("Drop glue en '{}': {}", function.name, message)]
            })?;
            if root == LayoutType::View {
                return Err(vec![format!(
                    "Drop glue: '{}' contiene una vista clasificada erróneamente como propietaria",
                    function.name
                )]);
            }
            roots.insert(root);
        }
    }

    build_drop_plans_for_roots(&verified_layouts, roots, target)
}

/// Validates type-layout facts carried by the self-contained Resource module.
/// The conversion is structural and does not consult an AST or frontend
/// snapshot.
pub(crate) fn verify_resource_type_layouts(
    layouts: &[crate::resource_ir::ResourceTypeLayout],
) -> Result<VerifiedTypeLayouts, Vec<String>> {
    verify_type_layouts(layouts)
}

/// Builds concrete Drop plans only from the verified Resource SSA function
/// signatures/locals/values and its extracted layout metadata.
pub(crate) fn build_resource_module_drop_plans(
    module: &crate::resource_ir::ResourceSsaModule,
    target: &TargetDataLayout,
) -> Result<BTreeMap<LayoutType, DropGluePlan>, Vec<String>> {
    let verified_layouts = verify_resource_type_layouts(&module.metadata.layouts)?;
    let mut roots = BTreeSet::new();
    for function in &module.functions {
        let types = std::iter::once(&function.return_type)
            .chain(function.locals.iter().map(|local| &local.1))
            .chain(function.values.iter().map(|value| &value.ty));
        for ty in types {
            if !ty.is_resource() {
                continue;
            }
            let root = layout_type_from_ir_type(ty).map_err(|message| {
                vec![format!("Drop glue en '{}': {}", function.name, message)]
            })?;
            if root == LayoutType::View {
                return Err(vec![format!(
                    "Drop glue: '{}' contiene una vista clasificada erróneamente como propietaria",
                    function.name
                )]);
            }
            roots.insert(root);
        }
    }
    build_drop_plans_for_roots(&verified_layouts, roots, target)
}

fn build_drop_plans_for_roots(
    verified_layouts: &VerifiedTypeLayouts,
    roots: BTreeSet<LayoutType>,
    target: &TargetDataLayout,
) -> Result<BTreeMap<LayoutType, DropGluePlan>, Vec<String>> {
    target.verify().map_err(|error| vec![error])?;

    let mut plans = BTreeMap::new();
    let mut errors = Vec::new();
    for root in roots {
        let plan = match DropGluePlan::build(verified_layouts, root.clone()) {
            Ok(plan) => plan,
            Err(mut plan_errors) => {
                errors.append(&mut plan_errors);
                continue;
            }
        };

        // Rust-native opaque resources and generated Future state machines are
        // deliberately not assigned a guessed C/ASM physical layout.
        if !layout_contains_rust_native_abi(verified_layouts, &root)
            && !layout_contains_deferred_async(verified_layouts, &root)
        {
            if let Err(error) = compute_type_layout(verified_layouts, &root, target) {
                errors.push(format!(
                    "layout físico de {:?} no verificable para el destino: {}",
                    root, error
                ));
                continue;
            }
        }
        // Preserve a concrete aggregate layout for owner structs whose fields
        // need no destructor. Backends still need the verified field offsets
        // and move width even though dropping this specialization is a no-op.
        if let Some(plan) = plan {
            plans.insert(root, plan);
        } else if let LayoutType::Named { name, args } = &root {
            if let Some(FrontendTypeLayout {
                generic_params,
                kind: FrontendTypeLayoutKind::Struct { fields },
                ..
            }) = verified_layouts.get(name)
            {
                let substitutions = generic_params
                    .iter()
                    .zip(args.iter())
                    .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
                    .collect::<BTreeMap<_, _>>();
                let fields = fields
                    .iter()
                    .map(|field| DropFieldCall {
                        name: field.name.clone(),
                        ty: substitute(&field.ty, &substitutions),
                    })
                    .collect();
                plans.insert(
                    root.clone(),
                    DropGluePlan {
                        root: root.clone(),
                        functions: BTreeMap::from([(root, DropGlueBody::Struct { fields })]),
                    },
                );
            }
        }
    }

    if errors.is_empty() {
        verify_drop_glue_plans(verified_layouts, &plans)?;
        Ok(plans)
    } else {
        errors.sort();
        errors.dedup();
        Err(errors)
    }
}
