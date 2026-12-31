//! Multi-function ownership/Drop conformance executor.
//!
//! This deterministic harness runs selected paths through verified frontend
//! CFGs. It executes ordered calls, transfers owned values between isolated
//! frames, and preserves owner identity across parameters and return slots.
//! Branch decisions are supplied by tests; this is not a source interpreter,
//! a production runtime, an FFI executor, or a backend.

mod calls;
mod entry;
mod execute_frame;
mod place_helpers;
mod state;
mod unwind;

pub(crate) use entry::execute_verified_drop_program_path;
pub(crate) use state::{DropOwnerId, DropProgramPaths};

#[cfg(test)]
mod tests;
