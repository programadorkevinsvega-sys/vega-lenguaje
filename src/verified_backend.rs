//! Canonical, verified input shared by production code generators.
//!
//! The compiler pipeline builds one self-contained Resource SSA module and its
//! low-level projection before this boundary. This type validates and binds
//! those canonical values without rebuilding them from the frontend.

use std::collections::BTreeMap;

use crate::{
    drop_glue::{DropGluePlan, TargetDataLayout},
    resource_ir::ResourceSsaModule,
    verified_ir::{self, LayoutType, Module},
};

#[derive(Debug)]
pub struct VerifiedBackendModule {
    source: Module,
    scalar_ssa: Option<Module>,
    drop_plans: BTreeMap<LayoutType, DropGluePlan>,
}

impl VerifiedBackendModule {
    /// Build every backend input from the same already-lowered typed frontend
    /// and reject the module unless all applicable representations verify.
    pub fn lower_and_verify(mut source: Module) -> Result<Self, Vec<String>> {
        verified_ir::verify(&source).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| format!("{}: {}", error.function, error.message))
                .collect::<Vec<_>>()
        })?;
        let resources = source
            .resource_ssa
            .as_ref()
            .ok_or_else(|| vec!["módulo sin Resource SSA canónica".into()])?;
        if source.resource_low_level.is_none() {
            return Err(vec!["módulo sin Resource low-level canónica".into()]);
        }
        verified_ir::verify_with_resources(&source, resources).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| format!("Resource SSA no canónica: {}", error.message))
                .collect::<Vec<_>>()
        })?;

        let drop_plans = crate::drop_glue::build_resource_module_drop_plans(
            resources,
            &TargetDataLayout::x86_64_sysv(),
        )
        .map_err(|errors| {
            errors
                .into_iter()
                .map(|error| format!("layout/Drop no verificable: {error}"))
                .collect::<Vec<_>>()
        })?;

        // Some resource-bearing programs are not yet representable in scalar
        // low-level SSA. Keep that route unavailable instead of approximating
        // the missing operations. When lowering succeeds, validate the result
        // before exposing it to either backend.
        // Keep the production scalar backend input independent from the
        // source frontend. Eligibility is decided here, while the verified
        // source facts are still available; emitters receive only CFG/SSA.
        let scalar_ssa = if drop_plans.is_empty()
            && resources.metadata.declarations.is_empty()
            && resources.metadata.borrow_contracts.is_empty()
            && resources
                .functions
                .iter()
                .all(|function| function.owner_model.definitions.is_empty())
            && source.frontend.is_some()
        {
            verified_ir::lower_scalar_frontend(&source)
                .ok()
                .filter(|module| verified_ir::verify(module).is_ok())
                .map(|mut module| {
                    module.frontend = None;
                    module.resource_ssa = None;
                    module.resource_low_level = None;
                    module
                })
        } else {
            None
        };

        // The backend bundle keeps only the canonical scalar and Resource
        // representations. The frontend snapshot remains in the caller's IR
        // value, not in the backend's verification dependency graph.
        source.frontend = None;

        Ok(Self {
            source,
            scalar_ssa,
            drop_plans,
        })
    }

    pub fn source(&self) -> &Module {
        &self.source
    }

    pub fn scalar_ssa(&self) -> Option<&Module> {
        self.scalar_ssa.as_ref()
    }

    pub fn resources(&self) -> &ResourceSsaModule {
        self.source
            .resource_ssa
            .as_ref()
            .expect("VerifiedBackendModule siempre contiene Resource SSA")
    }

    /// Canonical low-level projection of `resources()`, built and verified
    /// together with this bundle. Backends use this instead of reconstructing
    /// resource instructions from frontend data.
    pub fn resource_low_level(&self) -> &crate::verified_ir::ResourceLowLevelModule {
        self.source
            .resource_low_level
            .as_ref()
            .expect("VerifiedBackendModule siempre contiene Resource low-level")
    }

    pub fn drop_plans(&self) -> &BTreeMap<LayoutType, DropGluePlan> {
        &self.drop_plans
    }
}

#[cfg(test)]
#[path = "verified_backend/tests.rs"]
mod tests;
