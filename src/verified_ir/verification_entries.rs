pub fn verify(module: &Module) -> Result<(), Vec<Diagnostic>> {
    verify_with_target(module, &crate::drop_glue::TargetDataLayout::x86_64_sysv())
}

/// Verifies and preserves the exact Resource SSA value bound to a module.
/// A backend cannot substitute semantically different Resource operations or
/// independently reconstruct owner IDs. Resource SSA is self-contained and
/// validated from typed operations, extracted metadata and its OwnerModel; no
/// frontend snapshot is kept or re-lowered at this gate.
pub fn verify_with_resources(
    module: &Module,
    resources: &crate::resource_ir::ResourceSsaModule,
) -> Result<(), Vec<Diagnostic>> {
    verify(module)?;
    if module
        .resource_ssa
        .as_ref()
        .is_some_and(|linked| linked != resources)
    {
        return Err(vec![Diagnostic {
            function: "<módulo>".into(),
            block: None,
            instruction: None,
            message: "Resource SSA suministrada no es la instancia enlazada al módulo".into(),
        }]);
    }
    crate::resource_ir::verify(resources).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA inválida: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    Ok(())
}

/// Verify the module against an explicitly selected physical layout profile.
///
/// The default `verify` entry point remains x86-64 Linux/System V during the
/// backend migration. Selecting another layout profile does not make the
/// production C or ASM backend support that target.
pub fn verify_with_target(
    module: &Module,
    target: &crate::drop_glue::TargetDataLayout,
) -> Result<(), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut signatures = BTreeMap::new();

    if let Some(resources) = &module.resource_ssa {
        if let Err(errors) = crate::resource_ir::verify(resources) {
            diagnostics.extend(errors.into_iter().map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA enlazada inválida: {}", error.message),
            }));
        }
        let Some(lowered) = &module.resource_low_level else {
            diagnostics.push(Diagnostic {
                function: "<módulo>".into(),
                block: None,
                instruction: None,
                message: "Resource SSA enlazada sin lowering low-level de operaciones".into(),
            });
            return Err(diagnostics);
        };
        let expected = crate::resource_ir::lower_to_low_level(resources);
        if lowered != &expected {
            diagnostics.push(Diagnostic {
                function: "<módulo>".into(),
                block: None,
                instruction: None,
                message:
                    "instrucciones Resource low-level no corresponden a la Resource SSA enlazada"
                        .into(),
            });
        }
    } else if module.resource_low_level.is_some() {
        diagnostics.push(Diagnostic {
            function: "<módulo>".into(),
            block: None,
            instruction: None,
            message: "operaciones Resource low-level sin Resource SSA de origen".into(),
        });
    }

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

    if let Some(frontend) = &module.frontend {
        verify_frontend_module(frontend, target, &mut diagnostics);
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
