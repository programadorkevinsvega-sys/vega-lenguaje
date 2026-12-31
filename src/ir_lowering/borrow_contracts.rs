use crate::ast::{Item, Program};
use crate::verified_ir;

pub(crate) fn collect_borrow_contracts(
    program: &Program,
) -> Vec<verified_ir::FrontendBorrowContract> {
    let mut contracts = Vec::new();
    for item in &program.items {
        let Item::Extern(external) = item else {
            continue;
        };
        for function in &external.functions {
            let Some(return_origin) = function.from.as_ref() else {
                continue;
            };
            let params: Vec<String> = function
                .params
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect();
            if let Some(receiver) = function
                .params
                .iter()
                .find(|parameter| parameter.name == "self")
            {
                if let Some(receiver_ty) = receiver.ty.as_ref() {
                    let base = receiver_ty.name.clone();
                    for callee in [
                        format!("{base}.{}", function.name),
                        format!("{}.{}.{}", external.module, base, function.name),
                    ] {
                        contracts.push(verified_ir::FrontendBorrowContract {
                            callee,
                            params: params.clone(),
                            return_origin: return_origin.clone(),
                        });
                    }
                }
            } else {
                for callee in [
                    format!("{}::{}", external.module, function.name),
                    format!("{}.{}", external.module, function.name),
                ] {
                    contracts.push(verified_ir::FrontendBorrowContract {
                        callee,
                        params: params.clone(),
                        return_origin: return_origin.clone(),
                    });
                }
            }
        }
    }
    contracts.sort_by(|left, right| left.callee.cmp(&right.callee));
    contracts.dedup_by(|left, right| left.callee == right.callee);
    contracts
}
