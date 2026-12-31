use super::{verify_module, OwnerModelError, OwnerModule};

pub(crate) fn verify(module: &OwnerModule) -> Result<(), Vec<OwnerModelError>> {
    verify_module(&module.functions)
}
