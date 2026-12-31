use std::collections::BTreeSet;

use super::LifecycleRuntime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DynamicContainerId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DynamicElementId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DynamicElementRole {
    ListElement,
    MapKey,
    MapValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DynamicElementPlan {
    pub(crate) id: DynamicElementId,
    pub(crate) role: DynamicElementRole,
    /// Stable identity of the verified DropGluePlan used for this value.
    pub(crate) drop_plan: Option<String>,
    pub(crate) initialized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DynamicContainerPlan {
    pub(crate) id: DynamicContainerId,
    pub(crate) elements: Vec<DynamicElementPlan>,
    pub(crate) release_allocator_storage: bool,
}

impl DynamicContainerPlan {
    pub(crate) fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut ids = BTreeSet::new();
        for element in &self.elements {
            if !ids.insert(element.id) {
                errors.push(format!(
                    "contenedor {} repite el ID dinámico {}",
                    self.id.0, element.id.0
                ));
            }
            if element.initialized && element.drop_plan.is_none() {
                errors.push(format!(
                    "elemento {} inicializado sin plan Drop verificado",
                    element.id.0
                ));
            }
            if !element.initialized && element.drop_plan.is_some() {
                errors.push(format!(
                    "elemento {} no inicializado conserva un plan Drop activo",
                    element.id.0
                ));
            }
        }
        if !self.release_allocator_storage {
            errors.push(format!(
                "contenedor {} no declara liberación de su almacenamiento",
                self.id.0
            ));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Returns the element IDs that must be destroyed, in reverse insertion
    /// order. Uninitialized slots are never passed to Drop glue.
    pub(crate) fn destruction_order(&self) -> Result<Vec<DynamicElementId>, Vec<String>> {
        self.verify()?;
        Ok(self
            .elements
            .iter()
            .rev()
            .filter(|element| element.initialized)
            .map(|element| element.id)
            .collect())
    }
}

/// Consumes a verified plan, so a caller cannot accidentally execute the same
/// container destruction twice through this API.
pub(crate) fn execute_container_drop(
    plan: DynamicContainerPlan,
    runtime: &mut impl LifecycleRuntime,
) -> Result<(), Vec<String>> {
    plan.verify()?;
    for element in plan
        .elements
        .iter()
        .rev()
        .filter(|element| element.initialized)
    {
        runtime.drop_dynamic_element(
            plan.id,
            element.id,
            element.role,
            element
                .drop_plan
                .as_deref()
                .expect("verified initialized element has Drop glue"),
        );
    }
    runtime.release_container_storage(plan.id, plan.elements.len());
    Ok(())
}
