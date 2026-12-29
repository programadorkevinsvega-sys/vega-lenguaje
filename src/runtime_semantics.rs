//! Verified lifecycle contracts shared by runtime adapters and backend lowering.
//!
//! The submodules describe obligations rather than performing allocator,
//! FFI, unwinding, or target-specific operations.

mod async_lifecycle;
mod dynamic_container;
mod monomorphization;
mod target_abi;
mod unwind;

pub use async_lifecycle::{execute_async_cancellation, AsyncState, AsyncStateMachinePlan};
pub use dynamic_container::{
    execute_container_drop, DynamicContainerId, DynamicContainerPlan, DynamicElementId,
    DynamicElementPlan, DynamicElementRole,
};
pub use monomorphization::{ConcreteType, MonomorphizedInstance};
pub use target_abi::{CallingConvention, TargetAbiProfile, TargetArchitecture};
pub use unwind::{execute_unwind, FrameCleanup, UnwindFramePlan, UnwindPlan};

/// Runtime hooks implemented by the concrete allocator/FFI/backend adapter.
/// Plans decide what is destroyed; this trait performs the real effects.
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

#[cfg(test)]
#[path = "runtime_semantics/tests.rs"]
mod tests;
