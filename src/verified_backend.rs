//! Canonical, verified input shared by production code generators.
//!
//! Construction validates the frontend without retaining it. The bundle keeps
//! scalar SSA, Resource SSA, and Resource low-level representations separately
//! typed; backends receive only the representation they consume.

use std::collections::BTreeMap;

use crate::{
    drop_glue::{DropGluePlan, TargetDataLayout},
    resource_ir::{ResourceLowLevelModule, ResourceSsaModule},
    verified_ir::{self, Diagnostic, FrontendModule, LayoutType, ScalarLowLevelModule},
};

pub(crate) fn verify_resource_bundle(
    resources: &ResourceSsaModule,
    low_level: &ResourceLowLevelModule,
) -> Result<(), Vec<Diagnostic>> {
    crate::resource_ir::verify(resources).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA inválida: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    let expected = crate::resource_ir::lower_to_low_level(resources);
    if low_level != &expected {
        return Err(vec![Diagnostic {
            function: "<Resource low-level>".into(),
            block: None,
            instruction: None,
            message: "instrucciones Resource low-level no corresponden a la Resource SSA enlazada"
                .into(),
        }]);
    }
    Ok(())
}

#[derive(Debug)]
pub(crate) struct VerifiedBackendModule {
    scalar_ssa: Option<ScalarLowLevelModule>,
    resources: ResourceSsaModule,
    resource_low_level: ResourceLowLevelModule,
    drop_plans: BTreeMap<LayoutType, DropGluePlan>,
}

impl VerifiedBackendModule {
    /// Derive and verify every backend representation from one frontend module.
    /// The frontend is consumed and is not retained by the backend bundle.
    pub(crate) fn lower_and_verify(mut frontend: FrontendModule) -> Result<Self, Vec<String>> {
        verified_ir::verify_frontend(&frontend).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| format!("{}: {}", error.function, error.message))
                .collect::<Vec<_>>()
        })?;

        let mut resources = crate::resource_ir::lower_and_verify(&frontend).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| {
                    format!(
                        "{}: Resource SSA inválida: {}",
                        error.function, error.message
                    )
                })
                .collect::<Vec<_>>()
        })?;
        crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources).map_err(
            |errors| {
                errors
                    .into_iter()
                    .map(|error| format!("runtime instances: {}", error.message))
                    .collect::<Vec<_>>()
            },
        )?;
        let resource_low_level = crate::resource_ir::lower_to_low_level(&resources);
        verify_resource_bundle(&resources, &resource_low_level).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| format!("Resource SSA no canónica: {}", error.message))
                .collect::<Vec<_>>()
        })?;

        let drop_plans = crate::drop_glue::build_resource_module_drop_plans(
            &resources,
            &TargetDataLayout::x86_64_sysv(),
        )
        .map_err(|errors| {
            errors
                .into_iter()
                .map(|error| format!("layout/Drop no verificable: {error}"))
                .collect::<Vec<_>>()
        })?;

        let scalar_ssa = (drop_plans.is_empty()
            && resources.metadata.declarations.is_empty()
            && resources.metadata.borrow_contracts.is_empty()
            && resources
                .functions
                .iter()
                .all(|function| function.owner_model.definitions.is_empty()))
        .then(|| verified_ir::lower_scalar_frontend(&frontend))
        .and_then(Result::ok)
        .filter(|module| verified_ir::verify(module).is_ok());

        Ok(Self {
            scalar_ssa,
            resources,
            resource_low_level,
            drop_plans,
        })
    }

    pub(crate) fn scalar_ssa(&self) -> Option<&ScalarLowLevelModule> {
        self.scalar_ssa.as_ref()
    }

    pub(crate) fn resources(&self) -> &ResourceSsaModule {
        &self.resources
    }

    pub(crate) fn resource_low_level(&self) -> &ResourceLowLevelModule {
        &self.resource_low_level
    }

    pub(crate) fn drop_plans(&self) -> &BTreeMap<LayoutType, DropGluePlan> {
        &self.drop_plans
    }
}

#[cfg(test)]
#[path = "verified_backend/tests.rs"]
mod tests;
