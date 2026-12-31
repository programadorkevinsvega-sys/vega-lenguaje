use crate::ast::{Literal, Pattern};
use crate::verified_ir::{FrontendFunction, FrontendPattern};

use super::super::FunctionLowerer;
use super::helpers;

pub(super) fn verify_pattern(
    lowerer: &FunctionLowerer<'_>,
    function: &FrontendFunction,
    source: &Pattern,
    lowered: &FrontendPattern,
    diagnostics: &mut Vec<crate::verified_ir::Diagnostic>,
) {
    let matches = match (source, lowered) {
        (Pattern::Wildcard, FrontendPattern::Wildcard) => true,
        (Pattern::Lit(Literal::Bool(left)), FrontendPattern::Bool(right)) => left == right,
        (Pattern::Lit(Literal::Int(left)), FrontendPattern::I64(right)) => left == right,
        (Pattern::Lit(Literal::Float(left)), FrontendPattern::F64Bits(right)) => {
            left.to_bits() == *right
        }
        (Pattern::Lit(Literal::Str(left)), FrontendPattern::String(right)) => left == right,
        (Pattern::Bind(name), FrontendPattern::Bind(local)) if !super::super::is_upper(name) => {
            helpers::verify_local_name(lowerer, function, *local, name, diagnostics);
            true
        }
        (Pattern::Bind(name), FrontendPattern::Variant { name: actual, args })
            if super::super::is_upper(name) =>
        {
            name == actual && args.is_empty()
        }
        (
            Pattern::Variant { name, args },
            FrontendPattern::Variant {
                name: actual,
                args: lowered_args,
            },
        ) if name == actual && args.len() == lowered_args.len() => {
            for (source, lowered) in args.iter().zip(lowered_args) {
                verify_pattern(lowerer, function, source, lowered, diagnostics);
            }
            true
        }
        _ => false,
    };
    if !matches {
        diagnostics.push(lowerer.source_diagnostic(format!(
            "patrón IR {:?} distinto del patrón fuente {:?}",
            lowered, source
        )));
    }
}
