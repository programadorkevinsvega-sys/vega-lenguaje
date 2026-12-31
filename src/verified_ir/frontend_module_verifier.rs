pub(in crate::verified_ir) fn verify_frontend_module(
    module: &FrontendModule,
    target: &crate::drop_glue::TargetDataLayout,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Err(errors) = crate::resource_ir::lower_and_verify(module) {
        for error in errors {
            diagnostics.push(Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA inválida: {}", error.message),
            });
        }
    }

    fn contains_unresolved_generic(ty: &Type, parameters: &[String]) -> bool {
        match ty {
            Type::Resource(name) => parameters.iter().any(|parameter| parameter == name),
            Type::Vega { head, args, .. } => {
                parameters.iter().any(|parameter| parameter == head)
                    || args
                        .iter()
                        .any(|argument| contains_unresolved_generic(argument, parameters))
            }
            Type::Ref { pointee, .. } => contains_unresolved_generic(pointee, parameters),
            Type::Function { params, result } => {
                params
                    .iter()
                    .any(|parameter| contains_unresolved_generic(parameter, parameters))
                    || contains_unresolved_generic(result, parameters)
            }
            Type::Unit
            | Type::Bool
            | Type::I64
            | Type::F64
            | Type::String
            | Type::Unknown(_)
            | Type::AnyRead => false,
        }
    }

    let verified_layouts = match crate::drop_glue::verify_type_layouts(&module.layouts) {
        Ok(layouts) => Some(layouts),
        Err(errors) => {
            for error in errors {
                diagnostics.push(Diagnostic {
                    function: "<layouts>".to_string(),
                    block: None,
                    instruction: None,
                    message: error,
                });
            }
            None
        }
    };

    let mut declaration_names = BTreeSet::new();
    for declaration in &module.declarations {
        let key = (declaration.kind, declaration.name.clone());
        if declaration.name.trim().is_empty() || !declaration_names.insert(key) {
            diagnostics.push(Diagnostic {
                function: declaration.name.clone(),
                block: None,
                instruction: None,
                message: "declaración frontend con nombre vacío o duplicado".to_string(),
            });
        }
    }

    let mut borrow_contract_names = BTreeSet::new();
    for contract in &module.borrow_contracts {
        if contract.callee.trim().is_empty()
            || !borrow_contract_names.insert(contract.callee.clone())
        {
            diagnostics.push(Diagnostic {
                function: contract.callee.clone(),
                block: None,
                instruction: None,
                message: "contrato de préstamo externo con nombre vacío o duplicado".to_string(),
            });
        }
        let mut parameter_names = BTreeSet::new();
        if contract.params.iter().any(|parameter| {
            parameter.trim().is_empty() || !parameter_names.insert(parameter.clone())
        }) {
            diagnostics.push(Diagnostic {
                function: contract.callee.clone(),
                block: None,
                instruction: None,
                message: "contrato from externo con parámetros vacíos o duplicados".to_string(),
            });
        }
        if !parameter_names.contains(&contract.return_origin) {
            diagnostics.push(Diagnostic {
                function: contract.callee.clone(),
                block: None,
                instruction: None,
                message: format!(
                    "el origen from '{}' no pertenece a la firma externa",
                    contract.return_origin
                ),
            });
        }
    }

    for (index, conversion) in module.from_conversions.iter().enumerate() {
        let duplicate = module.from_conversions[..index].iter().any(|previous| {
            previous.source == conversion.source && previous.destination == conversion.destination
        });
        let function = module
            .functions
            .iter()
            .find(|function| function.name == conversion.function);
        let valid_signature = function.is_some_and(|function| {
            !function.is_async
                && function.generic_params.is_empty()
                && function.params.len() == 1
                && function.params[0].mode == conversion.parameter_mode
                && conversion.parameter_mode != ParamMode::Mut
                && function
                    .locals
                    .get(function.params[0].local.0 as usize)
                    .is_some_and(|local| local.ty == conversion.source)
                && function.return_type == conversion.destination
        });
        if duplicate
            || !valid_signature
            || !conversion.source.is_resource()
            || !conversion.destination.is_resource()
        {
            diagnostics.push(Diagnostic {
                function: conversion.function.clone(),
                block: None,
                instruction: None,
                message: "implementación From duplicada o firma fuente/destino no verificable"
                    .into(),
            });
        }
    }

    let mut names = BTreeSet::new();
    for function in &module.functions {
        if !names.insert(function.name.clone()) {
            diagnostics.push(frontend_error(function, "función frontend duplicada"));
        }
        verify_frontend_function(function, diagnostics);
        match crate::ownership_cfg::lower_function_with_conversions(
            function,
            &module.functions,
            &module.borrow_contracts,
            &module.from_conversions,
        ) {
            Ok(expected) if expected != function.ownership_cfg => {
                diagnostics.push(frontend_error(
                    function,
                    "el CFG de ownership no corresponde al frontend tipado",
                ));
            }
            Ok(_) => {}
            Err(errors) => {
                for error in errors {
                    diagnostics.push(frontend_error(function, error));
                }
            }
        }
        if let Err(errors) = crate::ownership_cfg::verify(function, &function.ownership_cfg) {
            for error in errors {
                diagnostics.push(frontend_error(function, error));
            }
        }
        if let Some(layouts) = &verified_layouts {
            for block in &function.ownership_cfg.blocks {
                for event in block.events() {
                    if let crate::ownership_cfg::OwnershipEvent::Drop { ty, .. } = event {
                        // Un parámetro T no tiene layout concreto en el módulo
                        // genérico. La obligación de Drop se conserva y debe
                        // resolverse al especializar T; nunca se emite glue
                        // suponiendo que T sea un escalar o un puntero.
                        // Defer the whole concrete plan until monomorphization
                        // whenever a generic parameter occurs at any depth.
                        let unresolved_parameter =
                            contains_unresolved_generic(ty, &function.generic_params);
                        if !unresolved_parameter {
                            let layout_type = crate::layout_contracts::layout_type_from_ir_type(ty);
                            let has_native_rust_layout =
                                layout_type.as_ref().is_ok_and(|layout_type| {
                                    crate::drop_glue::layout_contains_rust_native_abi(
                                        layouts,
                                        layout_type,
                                    )
                                });
                            let has_deferred_async =
                                layout_type.as_ref().is_ok_and(|layout_type| {
                                    crate::drop_glue::layout_contains_deferred_async(
                                        layouts,
                                        layout_type,
                                    )
                                });

                            if has_deferred_async && !function.is_async {
                                diagnostics.push(frontend_error(
                                    function,
                                    "Drop de Future requiere una función async hasta que exista el lowering de state machine",
                                ));
                            }
                            if !has_native_rust_layout && !has_deferred_async {
                                if let Err(error) = crate::drop_glue::compute_layout_for_ir_type(
                                    layouts, ty, target,
                                ) {
                                    diagnostics.push(frontend_error(
                                        function,
                                        format!("Drop sin layout físico verificable: {error}"),
                                    ));
                                }
                            }
                            match crate::drop_glue::build_drop_glue_for_type(layouts, ty) {
                                Ok(Some(plan))
                                    if !plan.is_fully_executable() && !function.is_async =>
                                {
                                    diagnostics.push(frontend_error(
                                        function,
                                        "Drop glue diferido solo puede permanecer dentro de una función async sin codegen",
                                    ));
                                }
                                Ok(_) => {}
                                Err(errors) => {
                                    for error in errors {
                                        diagnostics.push(frontend_error(
                                            function,
                                            format!("Drop sin layout/glue verificable: {error}"),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut specialization_names = BTreeSet::new();
    for instance in &module.monomorphized_instances {
        if !specialization_names.insert(instance.function.clone()) {
            diagnostics.push(Diagnostic {
                function: instance.function.clone(),
                block: None,
                instruction: None,
                message: "registro de monomorfización duplicado para una función".into(),
            });
        }
        if let Err(errors) = instance.verify() {
            for error in errors {
                diagnostics.push(Diagnostic {
                    function: instance.function.clone(),
                    block: None,
                    instruction: None,
                    message: format!("instancia monomorfizada inválida: {error}"),
                });
            }
        }
        let Some(function) = module
            .functions
            .iter()
            .find(|function| function.name == instance.function)
        else {
            diagnostics.push(Diagnostic {
                function: instance.function.clone(),
                block: None,
                instruction: None,
                message: "instancia monomorfizada sin función frontend correspondiente".into(),
            });
            continue;
        };
        if !function.generic_params.is_empty() {
            diagnostics.push(frontend_error(
                function,
                "una instancia monomorfizada conserva parámetros genéricos sin resolver",
            ));
        }

        if let Some(layouts) = &verified_layouts {
            let types = std::iter::once(&function.return_type)
                .chain(function.locals.iter().map(|local| &local.ty))
                .chain(function.expressions.iter().map(|expression| &expression.ty))
                .filter(|ty| ty.is_resource());
            let mut requires_drop = false;
            for ty in types {
                match crate::drop_glue::build_drop_glue_for_type(layouts, ty) {
                    Ok(Some(_)) => requires_drop = true,
                    Ok(None) => {}
                    Err(errors) => {
                        for error in errors {
                            diagnostics.push(frontend_error(
                                function,
                                format!("instancia sin plan Drop verificable: {error}"),
                            ));
                        }
                    }
                }
            }
            if requires_drop != instance.requires_drop_glue() {
                diagnostics.push(frontend_error(
                    function,
                    "el fingerprint Drop de la instancia no coincide con sus tipos propietarios concretos",
                ));
            }
        }
    }
}
use super::super::ParamMode;
use super::super::{Diagnostic, FrontendModule, Type};
use super::{frontend_error, verify_frontend_function};
use std::collections::BTreeSet;
