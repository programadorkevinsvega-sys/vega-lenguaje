pub fn lower_function_for_resource(
    function: &FrontendFunction,
    function_index: u32,
    layouts: &[FrontendTypeLayout],
    external_calls: &[String],
) -> Result<OwnerFunction, String> {
    lower_function(function, function_index, layouts, external_calls)
}
