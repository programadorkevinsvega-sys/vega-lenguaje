//! Canonical, verified input shared by production code generators.
//!
//! Production construction accepts only source-checked lowering output, then
//! validates the frontend, Resource SSA, low-level pairing, and Drop plans
//! without retaining the source frontend. Backends receive the verified bundle.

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
    crate::resource_ir::verify_resource_low_level_relation(resources, low_level).map_err(
        |errors| {
            errors
                .into_iter()
                .map(|error| Diagnostic {
                    function: error.function,
                    block: None,
                    instruction: None,
                    message: format!(
                        "instrucciones Resource low-level no corresponden a la Resource SSA enlazada: {}",
                        error.message
                    ),
                })
                .collect()
        },
    )
}

#[derive(Debug)]
pub(crate) struct VerifiedBackendModule {
    scalar_ssa: Option<ScalarLowLevelModule>,
    resources: ResourceSsaModule,
    resource_low_level: ResourceLowLevelModule,
    drop_plans: BTreeMap<LayoutType, DropGluePlan>,
}

impl VerifiedBackendModule {
    /// Derive and verify every backend representation from a source-checked
    /// frontend module. The frontend is consumed and is not retained.
    pub(crate) fn lower_and_verify(
        lowered: crate::ir_lowering::LoweredFrontendModule,
    ) -> Result<Self, Vec<String>> {
        Self::verify_and_build(lowered.into_frontend())
    }

    #[cfg(test)]
    pub(crate) fn lower_and_verify_unchecked_frontend(
        frontend: FrontendModule,
    ) -> Result<Self, Vec<String>> {
        Self::verify_and_build(frontend)
    }

    fn verify_and_build(mut frontend: FrontendModule) -> Result<Self, Vec<String>> {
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

        let scalar_eligible = drop_plans.is_empty()
            && resources.metadata.declarations.is_empty()
            && resources.metadata.borrow_contracts.is_empty()
            && resources
                .functions
                .iter()
                .all(|function| function.owner_model.definitions.is_empty());
        let scalar_ssa = if scalar_eligible {
            match verified_ir::lower_scalar_frontend_if_applicable(&frontend).map_err(|errors| {
                errors
                    .into_iter()
                    .map(|error| {
                        format!("{}: Scalar SSA inválida: {}", error.function, error.message)
                    })
                    .collect::<Vec<_>>()
            })? {
                verified_ir::ScalarLoweringOutcome::Available(module) => Some(module),
                verified_ir::ScalarLoweringOutcome::Unsupported(_diagnostics) => None,
            }
        } else {
            None
        };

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
