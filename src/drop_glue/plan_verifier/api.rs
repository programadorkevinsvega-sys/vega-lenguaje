use super::super::layout_model::VerifiedTypeLayouts;
use super::super::plan_model::{DropFieldCall, DropGlueBody, DropGluePlan};
use super::support::instantiate_type;
use super::walk::PlanVerifier;
use crate::frontend_model::{FrontendTypeLayoutKind, LayoutType};
use std::collections::BTreeMap;

/// Independently validates each reachable Drop body against verified layouts.
pub(crate) fn verify_drop_glue_plan(
    layouts: &VerifiedTypeLayouts,
    plan: &DropGluePlan,
) -> Result<(), Vec<String>> {
    let mut verifier = PlanVerifier::new(layouts, plan);
    let root_has_drop = verifier.visit(&plan.root, 0);

    if !root_has_drop
        && verifier.errors.is_empty()
        && verifier.expected.is_empty()
        && layout_only_plan_matches(layouts, plan)
    {
        return Ok(());
    }
    if !root_has_drop {
        verifier.errors.push(format!(
            "Drop glue: el tipo raíz {:?} no requiere destrucción",
            plan.root
        ));
    }

    for (ty, expected) in &verifier.expected {
        match plan.functions.get(ty) {
            Some(actual) if actual == expected => {}
            Some(_) => verifier.errors.push(format!(
                "Drop glue: el cuerpo para {:?} no coincide con su layout",
                ty
            )),
            None => verifier.errors.push(format!(
                "Drop glue: falta el cuerpo requerido para {:?}",
                ty
            )),
        }
    }
    for ty in plan.functions.keys() {
        if !verifier.expected.contains_key(ty) {
            verifier.errors.push(format!(
                "Drop glue: cuerpo inalcanzable o inesperado para {:?}",
                ty
            ));
        }
    }

    if verifier.errors.is_empty() {
        Ok(())
    } else {
        verifier.errors.sort();
        verifier.errors.dedup();
        Err(verifier.errors)
    }
}

pub(crate) fn verify_drop_glue_plans(
    layouts: &VerifiedTypeLayouts,
    plans: &BTreeMap<LayoutType, DropGluePlan>,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    for (root, plan) in plans {
        if root != &plan.root {
            errors.push(format!(
                "Drop glue: clave {:?} no coincide con la raíz {:?}",
                root, plan.root
            ));
            continue;
        }
        if let Err(mut plan_errors) = verify_drop_glue_plan(layouts, plan) {
            errors.append(&mut plan_errors);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        errors.sort();
        errors.dedup();
        Err(errors)
    }
}

fn layout_only_plan_matches(layouts: &VerifiedTypeLayouts, plan: &DropGluePlan) -> bool {
    let LayoutType::Named { name, args } = &plan.root else {
        return false;
    };
    let Some(layout) = layouts.get(name) else {
        return false;
    };
    if args.len() != layout.generic_params.len() {
        return false;
    }
    let FrontendTypeLayoutKind::Struct { fields } = &layout.kind else {
        return false;
    };
    let substitutions = layout
        .generic_params
        .iter()
        .zip(args)
        .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
        .collect::<BTreeMap<_, _>>();
    let fields = fields
        .iter()
        .map(|field| DropFieldCall {
            name: field.name.clone(),
            ty: instantiate_type(&field.ty, &substitutions),
        })
        .collect();
    BTreeMap::from([(plan.root.clone(), DropGlueBody::Struct { fields })]) == plan.functions
}
