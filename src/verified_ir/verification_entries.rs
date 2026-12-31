pub(crate) fn verify(module: &ScalarLowLevelModule) -> Result<(), Vec<Diagnostic>> {
    verify_scalar(module)
}

pub(crate) fn verify_frontend(frontend: &FrontendModule) -> Result<(), Vec<Diagnostic>> {
    verify_frontend_with_target(frontend, &crate::drop_glue::TargetDataLayout::x86_64_sysv())
}

pub(crate) fn verify_frontend_with_target(
    frontend: &FrontendModule,
    target: &crate::drop_glue::TargetDataLayout,
) -> Result<(), Vec<Diagnostic>> {
    verify_frontend_with_target_impl(frontend, target)
}

fn verify_scalar(module: &ScalarLowLevelModule) -> Result<(), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut signatures = BTreeMap::new();

    for function in &module.functions {
        if function.name.trim().is_empty() {
            diagnostics.push(Diagnostic::function(
                function,
                "el nombre de función no puede estar vacío",
            ));
            continue;
        }
        let signature = signature_of(function);
        if signatures
            .insert(function.name.clone(), signature)
            .is_some()
        {
            diagnostics.push(Diagnostic::function(
                function,
                format!("función duplicada '{}'", function.name),
            ));
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    for function in &module.functions {
        verify_function(function, &signatures, &mut diagnostics);
    }

    if diagnostics.is_empty() {
        Ok(())
    } else {
        diagnostics.sort_by(|left, right| {
            (&left.function, left.block, left.instruction, &left.message).cmp(&(
                &right.function,
                right.block,
                right.instruction,
                &right.message,
            ))
        });
        diagnostics.dedup();
        Err(diagnostics)
    }
}

fn verify_frontend_with_target_impl(
    frontend: &FrontendModule,
    target: &crate::drop_glue::TargetDataLayout,
) -> Result<(), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    verify_frontend_module(frontend, target, &mut diagnostics);
    if diagnostics.is_empty() {
        Ok(())
    } else {
        diagnostics.sort_by(|left, right| {
            (&left.function, left.block, left.instruction, &left.message).cmp(&(
                &right.function,
                right.block,
                right.instruction,
                &right.message,
            ))
        });
        diagnostics.dedup();
        Err(diagnostics)
    }
}

use super::frontend_verifier::verify_frontend_module;
use super::low_verifier_core::{signature_of, verify_function};
use super::{Diagnostic, FrontendModule, ScalarLowLevelModule};
use std::collections::BTreeMap;
