//! Verified lifecycle contracts shared by runtime adapters and backend lowering.
//!
//! The submodules describe obligations rather than performing allocator,
//! FFI, unwinding, or target-specific operations.

#[cfg(test)]
mod async_lifecycle;
#[cfg(test)]
mod dynamic_container;
#[cfg(test)]
mod target_abi;
#[cfg(test)]
mod unwind;

pub(crate) use crate::frontend_model::monomorphization::{ConcreteType, MonomorphizedInstance};
#[cfg(test)]
pub(crate) use async_lifecycle::{execute_async_cancellation, AsyncState, AsyncStateMachinePlan};
#[cfg(test)]
pub(crate) use dynamic_container::{
    execute_container_drop, DynamicContainerId, DynamicContainerPlan, DynamicElementId,
    DynamicElementPlan, DynamicElementRole,
};
#[cfg(test)]
pub(crate) use target_abi::{CallingConvention, TargetAbiProfile};
#[cfg(test)]
pub(crate) use unwind::{execute_unwind, FrameCleanup, UnwindFramePlan, UnwindPlan};

/// Runtime hooks implemented by the concrete allocator/FFI/backend adapter.
/// Plans decide what is destroyed; this trait performs the real effects.
#[cfg(test)]
pub(crate) trait LifecycleRuntime {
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

#[cfg(test)]
#[path = "runtime_semantics/tests.rs"]
mod tests;
