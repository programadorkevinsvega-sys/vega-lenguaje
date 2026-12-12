//! Verified lifecycle contracts shared by runtime adapters and backend lowering.
//!
//! This module deliberately describes obligations rather than performing
//! allocator, FFI, unwinding, or target-specific operations. A backend may
//! consume a plan only after its verifier accepts the complete contract.

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DynamicContainerId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DynamicElementId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicElementRole {
    ListElement,
    MapKey,
    MapValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicElementPlan {
    pub id: DynamicElementId,
    pub role: DynamicElementRole,
    /// Stable identity of the verified DropGluePlan used for this value.
    pub drop_plan: Option<String>,
    pub initialized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicContainerPlan {
    pub id: DynamicContainerId,
    pub elements: Vec<DynamicElementPlan>,
    pub release_allocator_storage: bool,
}

impl DynamicContainerPlan {
    pub fn verify(&self) -> Result<(), Vec<String>> {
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
    pub fn destruction_order(&self) -> Result<Vec<DynamicElementId>, Vec<String>> {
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConcreteType {
    Unit,
    Bool,
    I64,
    F64,
    String,
    Ref {
        mutable: bool,
        pointee: Box<ConcreteType>,
    },
    Named {
        path: String,
        args: Vec<ConcreteType>,
    },
}

impl ConcreteType {
    pub fn verify_concrete(&self) -> Result<(), String> {
        match self {
            Self::Named { path, .. } if path.is_empty() => {
                Err("instancia monomorfizada con ruta de tipo vacía".into())
            }
            Self::Named { args, .. } => {
                for arg in args {
                    arg.verify_concrete()?;
                }
                Ok(())
            }
            Self::Ref { pointee, .. } => pointee.verify_concrete(),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonomorphizedInstance {
    pub function: String,
    pub type_args: Vec<ConcreteType>,
    pub layout_fingerprint: String,
    pub drop_fingerprint: Option<String>,
}

impl MonomorphizedInstance {
    pub fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.function.is_empty() {
            errors.push("instancia monomorfizada sin nombre de función".into());
        }
        if self.layout_fingerprint.is_empty() {
            errors.push(format!(
                "instancia '{}' sin fingerprint de layout concreto",
                self.function
            ));
        }
        for ty in &self.type_args {
            if let Err(error) = ty.verify_concrete() {
                errors.push(format!("instancia '{}': {error}", self.function));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn requires_drop_glue(&self) -> bool {
        self.drop_fingerprint.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameCleanup {
    EndLoan { loan_id: u64 },
    DropLocal { local_id: u32, drop_plan: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnwindFramePlan {
    pub frame_id: u64,
    /// Actions are already ordered in reverse acquisition/initialization order.
    pub cleanup: Vec<FrameCleanup>,
}

impl UnwindFramePlan {
    pub fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut loans = BTreeSet::new();
        let mut locals = BTreeSet::new();
        for action in &self.cleanup {
            match action {
                FrameCleanup::EndLoan { loan_id } => {
                    if !loans.insert(*loan_id) {
                        errors.push(format!(
                            "frame {} finaliza dos veces el préstamo {}",
                            self.frame_id, loan_id
                        ));
                    }
                }
                FrameCleanup::DropLocal {
                    local_id,
                    drop_plan,
                } => {
                    if !locals.insert(*local_id) {
                        errors.push(format!(
                            "frame {} destruye dos veces el local {}",
                            self.frame_id, local_id
                        ));
                    }
                    if drop_plan.is_empty() {
                        errors.push(format!(
                            "frame {} destruye local {} sin plan Drop",
                            self.frame_id, local_id
                        ));
                    }
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnwindPlan {
    /// Frames are ordered from the currently executing frame to its callers.
    pub frames: Vec<UnwindFramePlan>,
}

impl UnwindPlan {
    pub fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut frame_ids = BTreeSet::new();
        for frame in &self.frames {
            if !frame_ids.insert(frame.frame_id) {
                errors.push(format!("frame {} repetido durante unwind", frame.frame_id));
            }
            if let Err(frame_errors) = frame.verify() {
                errors.extend(frame_errors);
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn cleanup_sequence(&self) -> Result<Vec<(u64, FrameCleanup)>, Vec<String>> {
        self.verify()?;
        Ok(self
            .frames
            .iter()
            .flat_map(|frame| {
                frame
                    .cleanup
                    .iter()
                    .cloned()
                    .map(move |action| (frame.frame_id, action))
            })
            .collect())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsyncState {
    pub state_id: u32,
    /// Fields definitely initialized when this state is suspended.
    pub initialized_fields: Vec<u32>,
    /// Cancellation cleanup in reverse initialization order.
    pub cancellation_drop_order: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsyncStateMachinePlan {
    pub state_field_count: u32,
    pub states: Vec<AsyncState>,
}

impl AsyncStateMachinePlan {
    pub fn verify(&self) -> Result<(), Vec<String>> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetArchitecture {
    X86_64,
    AArch64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallingConvention {
    SystemV,
    Aapcs64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetAbiProfile {
    pub triple: String,
    pub architecture: TargetArchitecture,
    pub pointer_width: u8,
    pub little_endian: bool,
    pub stack_alignment: u8,
    pub calling_convention: CallingConvention,
}

impl TargetAbiProfile {
    pub fn x86_64_linux() -> Self {
        Self {
            triple: "x86_64-unknown-linux-gnu".into(),
            architecture: TargetArchitecture::X86_64,
            pointer_width: 64,
            little_endian: true,
            stack_alignment: 16,
            calling_convention: CallingConvention::SystemV,
        }
    }

    pub fn aarch64_linux() -> Self {
        Self {
            triple: "aarch64-unknown-linux-gnu".into(),
            architecture: TargetArchitecture::AArch64,
            pointer_width: 64,
            little_endian: true,
            stack_alignment: 16,
            calling_convention: CallingConvention::Aapcs64,
        }
    }

    pub fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.triple.is_empty() {
            errors.push("perfil ABI sin target triple".into());
        }
        if self.pointer_width != 64 {
            errors.push("los perfiles Vega actuales requieren punteros de 64 bits".into());
        }
        if !self.little_endian {
            errors.push("el perfil ABI big-endian no está implementado".into());
        }
        if self.stack_alignment != 16 {
            errors.push("el ABI seleccionado requiere alineación de stack de 16 bytes".into());
        }
        let expected = match self.architecture {
            TargetArchitecture::X86_64 => CallingConvention::SystemV,
            TargetArchitecture::AArch64 => CallingConvention::Aapcs64,
        };
        if self.calling_convention != expected {
            errors.push("calling convention incompatible con la arquitectura".into());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// Runtime hooks implemented by the concrete allocator/FFI/backend adapter.
/// The plans decide *what* is destroyed; this trait performs the real effects.
pub trait LifecycleRuntime {
    fn drop_dynamic_element(
        &mut self,
        container: DynamicContainerId,
        element: DynamicElementId,
        role: DynamicElementRole,
        drop_plan: &str,
    );
    fn release_container_storage(&mut self, container: DynamicContainerId, element_count: usize);
    fn end_loan(&mut self, frame: u64, loan_id: u64);
    fn drop_local(&mut self, frame: u64, local_id: u32, drop_plan: &str);
    fn drop_async_field(&mut self, state: u32, field: u32);
}

/// Consumes a verified plan, so a caller cannot accidentally execute the same
/// container destruction twice through this API.
pub fn execute_container_drop(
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

pub fn execute_unwind(
    plan: UnwindPlan,
    runtime: &mut impl LifecycleRuntime,
) -> Result<(), Vec<String>> {
    plan.verify()?;
    for frame in plan.frames {
        for action in frame.cleanup {
            match action {
                FrameCleanup::EndLoan { loan_id } => runtime.end_loan(frame.frame_id, loan_id),
                FrameCleanup::DropLocal {
                    local_id,
                    drop_plan,
                } => {
                    runtime.drop_local(frame.frame_id, local_id, &drop_plan);
                }
            }
        }
    }
    Ok(())
}

pub fn execute_async_cancellation(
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

#[cfg(test)]
mod tests {
    use super::*;

    fn element(id: u64, role: DynamicElementRole, initialized: bool) -> DynamicElementPlan {
        DynamicElementPlan {
            id: DynamicElementId(id),
            role,
            drop_plan: initialized.then(|| "drop:String".into()),
            initialized,
        }
    }

    #[test]
    fn dynamic_container_drops_initialized_elements_in_reverse_order() {
        let plan = DynamicContainerPlan {
            id: DynamicContainerId(1),
            elements: vec![
                element(10, DynamicElementRole::ListElement, true),
                element(11, DynamicElementRole::ListElement, false),
                element(12, DynamicElementRole::ListElement, true),
            ],
            release_allocator_storage: true,
        };
        assert_eq!(
            plan.destruction_order().unwrap(),
            vec![DynamicElementId(12), DynamicElementId(10)]
        );
    }

    #[test]
    fn dynamic_container_rejects_duplicate_element_ids() {
        let plan = DynamicContainerPlan {
            id: DynamicContainerId(1),
            elements: vec![
                element(10, DynamicElementRole::MapKey, true),
                element(10, DynamicElementRole::MapValue, true),
            ],
            release_allocator_storage: true,
        };
        assert!(plan.verify().unwrap_err()[0].contains("repite el ID"));
    }

    #[test]
    fn monomorphized_instance_requires_concrete_layout_identity() {
        let instance = MonomorphizedInstance {
            function: "consume".into(),
            type_args: vec![ConcreteType::Named {
                path: "List".into(),
                args: vec![ConcreteType::String],
            }],
            layout_fingerprint: "layout:List<String>".into(),
            drop_fingerprint: Some("drop:List<String>".into()),
        };
        assert!(instance.verify().is_ok());
        assert!(instance.requires_drop_glue());
    }

    #[test]
    fn unwind_cleans_frames_in_caller_order_without_duplicate_drops() {
        let plan = UnwindPlan {
            frames: vec![
                UnwindFramePlan {
                    frame_id: 2,
                    cleanup: vec![FrameCleanup::DropLocal {
                        local_id: 4,
                        drop_plan: "drop:String".into(),
                    }],
                },
                UnwindFramePlan {
                    frame_id: 1,
                    cleanup: vec![FrameCleanup::DropLocal {
                        local_id: 3,
                        drop_plan: "drop:List<String>".into(),
                    }],
                },
            ],
        };
        assert_eq!(plan.cleanup_sequence().unwrap().len(), 2);
    }

    #[test]
    fn async_cancellation_requires_exactly_initialized_fields() {
        let plan = AsyncStateMachinePlan {
            state_field_count: 3,
            states: vec![AsyncState {
                state_id: 1,
                initialized_fields: vec![0, 2],
                cancellation_drop_order: vec![2, 0],
            }],
        };
        assert!(plan.verify().is_ok());
    }

    #[test]
    fn async_cancellation_rejects_missing_field_cleanup() {
        let plan = AsyncStateMachinePlan {
            state_field_count: 2,
            states: vec![AsyncState {
                state_id: 0,
                initialized_fields: vec![0, 1],
                cancellation_drop_order: vec![1],
            }],
        };
        assert!(plan.verify().unwrap_err()[0].contains("exactamente"));
    }

    #[derive(Default)]
    struct RecordingRuntime {
        events: Vec<String>,
    }

    impl LifecycleRuntime for RecordingRuntime {
        fn drop_dynamic_element(
            &mut self,
            container: DynamicContainerId,
            element: DynamicElementId,
            role: DynamicElementRole,
            drop_plan: &str,
        ) {
            self.events.push(format!(
                "element:{}:{}:{role:?}:{drop_plan}",
                container.0, element.0
            ));
        }

        fn release_container_storage(
            &mut self,
            container: DynamicContainerId,
            element_count: usize,
        ) {
            self.events
                .push(format!("release:{}:{element_count}", container.0));
        }

        fn end_loan(&mut self, frame: u64, loan_id: u64) {
            self.events.push(format!("loan:{frame}:{loan_id}"));
        }

        fn drop_local(&mut self, frame: u64, local_id: u32, drop_plan: &str) {
            self.events
                .push(format!("local:{frame}:{local_id}:{drop_plan}"));
        }

        fn drop_async_field(&mut self, state: u32, field: u32) {
            self.events.push(format!("async:{state}:{field}"));
        }
    }

    #[test]
    fn container_executor_drops_each_dynamic_id_then_releases_storage() {
        let plan = DynamicContainerPlan {
            id: DynamicContainerId(9),
            elements: vec![
                element(1, DynamicElementRole::MapKey, true),
                element(2, DynamicElementRole::MapValue, true),
            ],
            release_allocator_storage: true,
        };
        let mut runtime = RecordingRuntime::default();
        execute_container_drop(plan, &mut runtime).unwrap();
        assert_eq!(
            runtime.events,
            vec![
                "element:9:2:MapValue:drop:String",
                "element:9:1:MapKey:drop:String",
                "release:9:2",
            ]
        );
    }

    #[test]
    fn unwind_executor_runs_every_frame_cleanup_in_declared_order() {
        let plan = UnwindPlan {
            frames: vec![UnwindFramePlan {
                frame_id: 7,
                cleanup: vec![
                    FrameCleanup::EndLoan { loan_id: 4 },
                    FrameCleanup::DropLocal {
                        local_id: 3,
                        drop_plan: "drop:String".into(),
                    },
                ],
            }],
        };
        let mut runtime = RecordingRuntime::default();
        execute_unwind(plan, &mut runtime).unwrap();
        assert_eq!(runtime.events, vec!["loan:7:4", "local:7:3:drop:String"]);
    }

    #[test]
    fn async_cancellation_executor_drops_only_the_suspended_state_fields() {
        let plan = AsyncStateMachinePlan {
            state_field_count: 3,
            states: vec![AsyncState {
                state_id: 2,
                initialized_fields: vec![0, 2],
                cancellation_drop_order: vec![2, 0],
            }],
        };
        let mut runtime = RecordingRuntime::default();
        execute_async_cancellation(&plan, 2, &mut runtime).unwrap();
        assert_eq!(runtime.events, vec!["async:2:2", "async:2:0"]);
    }

    #[test]
    fn target_profiles_validate_abi_contracts_without_claiming_codegen() {
        assert!(TargetAbiProfile::x86_64_linux().verify().is_ok());
        assert!(TargetAbiProfile::aarch64_linux().verify().is_ok());
        let mut invalid = TargetAbiProfile::aarch64_linux();
        invalid.calling_convention = CallingConvention::SystemV;
        assert!(invalid.verify().is_err());
    }
}
