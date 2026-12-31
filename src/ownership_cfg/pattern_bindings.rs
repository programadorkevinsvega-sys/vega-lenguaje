use super::{FrontendPattern, LocalId};

pub(super) fn collect_pattern_bindings(pattern: &FrontendPattern, output: &mut Vec<LocalId>) {
    match pattern {
        FrontendPattern::Bind(local) => output.push(*local),
        FrontendPattern::Variant { args, .. } => {
            for argument in args {
                collect_pattern_bindings(argument, output);
            }
        }
        FrontendPattern::Wildcard
        | FrontendPattern::Bool(_)
        | FrontendPattern::I64(_)
        | FrontendPattern::F64Bits(_)
        | FrontendPattern::String(_) => {}
    }
}
