use std::collections::BTreeSet;

use super::LifecycleRuntime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AsyncState {
    pub(crate) state_id: u32,
    /// Fields definitely initialized when this state is suspended.
    pub(crate) initialized_fields: Vec<u32>,
    /// Cancellation cleanup in reverse initialization order.
    pub(crate) cancellation_drop_order: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AsyncStateMachinePlan {
    pub(crate) state_field_count: u32,
    pub(crate) states: Vec<AsyncState>,
}

impl AsyncStateMachinePlan {
    pub(crate) fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut state_ids = BTreeSet::new();
        for state in &self.states {
            if !state_ids.insert(state.state_id) {
                errors.push(format!("estado async {} duplicado", state.state_id));
            }
            let initialized = state
                .initialized_fields
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();
            let dropped = state
                .cancellation_drop_order
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();
            if initialized.len() != state.initialized_fields.len() {
                errors.push(format!(
                    "estado async {} repite un campo inicializado",
                    state.state_id
                ));
            }
            if dropped.len() != state.cancellation_drop_order.len() {
                errors.push(format!(
                    "estado async {} repite un campo en cancelación",
                    state.state_id
                ));
            }
            if initialized != dropped {
                errors.push(format!(
                    "estado async {} no destruye exactamente sus campos inicializados",
                    state.state_id
                ));
            }
            if initialized
                .iter()
                .any(|field| *field >= self.state_field_count)
            {
                errors.push(format!(
                    "estado async {} referencia un campo fuera del layout",
                    state.state_id
                ));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

pub(crate) fn execute_async_cancellation(
    plan: &AsyncStateMachinePlan,
    state_id: u32,
    runtime: &mut impl LifecycleRuntime,
) -> Result<(), Vec<String>> {
    plan.verify()?;
    let Some(state) = plan.states.iter().find(|state| state.state_id == state_id) else {
        return Err(vec![format!("estado async {} no existe", state_id)]);
    };
    for field in &state.cancellation_drop_order {
        runtime.drop_async_field(state_id, *field);
    }
    Ok(())
}
