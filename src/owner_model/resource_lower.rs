use super::{lower_function, OwnerFunction};
use crate::verified_ir::{FrontendFunction, FrontendTypeLayout};

pub(crate) fn lower_function_for_resource(
    function: &FrontendFunction,
    function_index: u32,
    layouts: &[FrontendTypeLayout],
    external_calls: &[String],
) -> Result<OwnerFunction, String> {
    lower_function(function, function_index, layouts, external_calls)
}
