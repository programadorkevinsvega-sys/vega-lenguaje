use std::collections::{BTreeMap, BTreeSet};

use super::{runtime_concrete_type, stable_fingerprint, SpecializationInfo};

/// Materializes the runtime monomorphization records from concrete frontend
/// functions, verified physical layouts, and the exact Drop plans those
/// functions require.
pub(crate) fn build_runtime_instances(
    specializations: &[SpecializationInfo],
    module: &crate::verified_ir::FrontendModule,
    drop_plans: &BTreeMap<crate::verified_ir::LayoutType, crate::drop_glue::DropGluePlan>,
    target: &crate::drop_glue::TargetDataLayout,
) -> Result<Vec<crate::runtime_semantics::MonomorphizedInstance>, Vec<String>> {
    let verified_layouts = crate::drop_glue::verify_type_layouts(&module.layouts)?;
    target.verify().map_err(|error| vec![error])?;
    let mut instances = Vec::new();
    let mut errors = Vec::new();

    for specialization in specializations {
        let Some(function) = module
            .functions
            .iter()
            .find(|function| function.name == specialization.function)
        else {
            errors.push(format!(
                "la especialización '{}' no existe en el frontend concreto",
                specialization.function
            ));
            continue;
        };
        if !function.generic_params.is_empty() {
            errors.push(format!(
                "la función '{}' conserva parámetros genéricos tras especializar",
                function.name
            ));
            continue;
        }

        let type_args = match specialization
            .type_args
            .iter()
            .map(runtime_concrete_type)
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(args) => args,
            Err(error) => {
                errors.push(format!("instancia '{}': {error}", function.name));
                continue;
            }
        };

        let mut roots = BTreeSet::new();
        let types = std::iter::once(&function.return_type)
            .chain(function.locals.iter().map(|local| &local.ty))
            .chain(function.expressions.iter().map(|expression| &expression.ty));
        for ty in types {
            match crate::layout_contracts::layout_type_from_ir_type(ty) {
                Ok(crate::verified_ir::LayoutType::View) => {}
                Ok(root) => {
                    roots.insert(root);
                }
                Err(message) => errors.push(format!(
                    "layout de '{}' no materializable para fingerprint: {}",
                    function.name, message
                )),
            }
        }

        let mut computed_layouts = Vec::new();
        let mut delegated_layouts = Vec::new();
        for root in &roots {
            if crate::drop_glue::layout_contains_rust_native_abi(&verified_layouts, root) {
                delegated_layouts.push((root.clone(), "rust-native".to_string()));
            } else if crate::drop_glue::layout_contains_deferred_async(&verified_layouts, root) {
                delegated_layouts.push((root.clone(), "async-state-machine".to_string()));
            } else {
                match crate::drop_glue::compute_type_layout(&verified_layouts, root, target) {
                    Ok(layout) => computed_layouts.push(layout),
                    Err(error) => errors.push(format!(
                        "fingerprint de layout de '{}' para {:?}: {}",
                        function.name, root, error
                    )),
                }
            }
        }

        let mut function_drop_plans = Vec::new();
        let owned_types = std::iter::once(&function.return_type)
            .chain(function.locals.iter().map(|local| &local.ty))
            .chain(function.expressions.iter().map(|expression| &expression.ty))
            .filter(|ty| ty.is_resource());
        for ty in owned_types {
            match crate::layout_contracts::layout_type_from_ir_type(ty) {
                Ok(root) => {
                    if let Some(plan) = drop_plans.get(&root) {
                        // Aggregate layout-only plans exist for concrete
                        // structs whose fields have no destructor. They are
                        // useful to backend layout consumers, but must not be
                        // included in the monomorphized Drop fingerprint.
                        match crate::drop_glue::DropGluePlan::build(&verified_layouts, root.clone())
                        {
                            Ok(Some(_)) => function_drop_plans.push((root, plan.clone())),
                            Ok(None) => {}
                            Err(plan_errors) => errors.extend(plan_errors),
                        }
                    } else {
                        match crate::drop_glue::DropGluePlan::build(&verified_layouts, root.clone()) {
                            Ok(None) => {}
                            Ok(Some(_)) => errors.push(format!(
                                "la instancia '{}' requiere DropGluePlan para {:?}, pero no fue conectado al módulo",
                                function.name, root
                            )),
                            Err(plan_errors) => errors.extend(plan_errors),
                        }
                    }
                }
                Err(message) => errors.push(format!(
                    "Drop fingerprint de '{}': {}",
                    function.name, message
                )),
            }
        }
        function_drop_plans.sort_by(|left, right| left.0.cmp(&right.0));
        function_drop_plans.dedup_by(|left, right| left.0 == right.0);

        let layout_fingerprint = stable_fingerprint(&(
            &function.name,
            &type_args,
            &computed_layouts,
            &delegated_layouts,
        ));
        let drop_fingerprint = if function_drop_plans.is_empty() {
            None
        } else {
            Some(stable_fingerprint(&function_drop_plans))
        };

        let instance = crate::runtime_semantics::MonomorphizedInstance {
            function: function.name.clone(),
            type_args,
            layout_fingerprint,
            drop_fingerprint,
        };
        if let Err(instance_errors) = instance.verify() {
            errors.extend(instance_errors);
        } else {
            instances.push(instance);
        }
    }

    if errors.is_empty() {
        Ok(instances)
    } else {
        errors.sort();
        errors.dedup();
        Err(errors)
    }
}
