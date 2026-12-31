use super::{lower_function, OwnerModelError, OwnerModule};
use crate::verified_ir::FrontendModule;

pub(crate) fn lower(module: &FrontendModule) -> Result<OwnerModule, Vec<OwnerModelError>> {
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    for (index, function) in module.functions.iter().enumerate() {
        match u32::try_from(index)
            .map_err(|_| "demasiadas funciones".to_string())
            .and_then(|index| {
                lower_function(function, index, &module.layouts, &module.external_calls)
            }) {
            Ok(function) => functions.push(function),
            Err(message) => errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message,
            }),
        }
    }
    if errors.is_empty() {
        Ok(OwnerModule { functions })
    } else {
        Err(errors)
    }
}
