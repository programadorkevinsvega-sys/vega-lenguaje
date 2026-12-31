use super::{Builder, FrontendBorrowContract, FrontendFunction, OwnershipCfg};

#[cfg(test)]
pub(crate) fn lower_function(
    function: &FrontendFunction,
    functions: &[FrontendFunction],
    borrow_contracts: &[FrontendBorrowContract],
) -> Result<OwnershipCfg, Vec<String>> {
    lower_function_with_conversions(function, functions, borrow_contracts, &[])
}

pub(crate) fn lower_function_with_conversions(
    function: &FrontendFunction,
    functions: &[FrontendFunction],
    borrow_contracts: &[FrontendBorrowContract],
    from_conversions: &[crate::frontend_model::FrontendFromConversion],
) -> Result<OwnershipCfg, Vec<String>> {
    Builder::new(function, functions, borrow_contracts, from_conversions).lower()
}
