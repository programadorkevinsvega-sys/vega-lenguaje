use crate::ast::{Item, Program};
use crate::checker::OwnershipFacts;
use crate::typeck::TypeFacts;
use crate::verified_ir;

use super::borrow_contracts::collect_borrow_contracts;
use super::declarations::collect_declarations;
use super::external_metadata::{
    collect_external_calls, collect_external_generics, collect_from_conversions,
};
use super::type_layouts::collect_type_layouts;
use super::type_support::{collect_copy_types, collect_module_names};
use super::FrontendModule;
use super::FunctionLowerer;

pub(crate) fn lower(
    program: &Program,
    type_facts: &TypeFacts,
    ownership_facts: &OwnershipFacts,
) -> Result<FrontendModule, Vec<verified_ir::Diagnostic>> {
    let copy_types = collect_copy_types(program);
    let module_names = collect_module_names(program);
    let borrow_contracts = collect_borrow_contracts(program);
    let declarations = collect_declarations(program);
    let external_calls = collect_external_calls(program);
    let external_generics = collect_external_generics(program);
    let layouts = collect_type_layouts(program);
    let mut functions = Vec::new();
    let mut errors = Vec::new();

    for item in &program.items {
        match item {
            Item::Fn(function) if function.body.is_some() => {
                let lowerer = FunctionLowerer::new(
                    function,
                    function.name.clone(),
                    None,
                    type_facts,
                    ownership_facts,
                    &copy_types,
                    &module_names,
                );
                match lowerer.lower() {
                    Ok(function) => functions.push(function),
                    Err(mut diagnostics) => errors.append(&mut diagnostics),
                }
            }
            Item::Impl(implementation) => {
                let owner = implementation
                    .for_type
                    .as_ref()
                    .unwrap_or(&implementation.target);
                let label_head = owner.name.clone();
                for function in &implementation.fns {
                    if function.body.is_none() {
                        continue;
                    }
                    let label = implementation.method_identity(function);
                    let lowerer = FunctionLowerer::new(
                        function,
                        label,
                        Some(owner),
                        type_facts,
                        ownership_facts,
                        &copy_types,
                        &module_names,
                    );
                    match lowerer.lower() {
                        Ok(function) => functions.push(function),
                        Err(mut diagnostics) => errors.append(&mut diagnostics),
                    }
                }
                if let Some(trait_type) = &implementation.for_type {
                    if let Some(Item::Trait(trait_decl)) = program.items.iter().find(|item| {
                        matches!(item, Item::Trait(declaration) if declaration.name == implementation.target.name)
                    }) {
                        for method in &trait_decl.fns {
                            if method.body.is_none()
                                || implementation
                                    .fns
                                    .iter()
                                    .any(|implemented| implemented.name == method.name)
                            {
                                continue;
                            }
                            let trait_label = format!("{}.{}", label_head, method.name);
                            let lowerer = FunctionLowerer::new(
                                method,
                                trait_label,
                                Some(trait_type),
                                type_facts,
                                ownership_facts,
                                &copy_types,
                                &module_names,
                            );
                            match lowerer.lower() {
                                Ok(function) => functions.push(function),
                                Err(mut diagnostics) => errors.append(&mut diagnostics),
                            }
                        }
                    }
                }
            }
            // Trait declarations are templates. Their bodies are specialized
            // through concrete impls by the existing frontend/codegen; they
            // do not become standalone runtime functions in this IR version.
            Item::Import(_)
            | Item::Struct(_)
            | Item::Enum(_)
            | Item::Trait(_)
            | Item::Extern(_) => {}
            Item::Fn(_) => {}
        }
    }

    if !errors.is_empty() {
        errors.sort_by(|left, right| {
            (&left.function, &left.message).cmp(&(&right.function, &right.message))
        });
        errors.dedup();
        return Err(errors);
    }

    // Las plantillas genéricas no llegan a CFG ni a los backends. Primero
    // resolvemos cada llamada comprobada a una instancia concreta y luego
    // construimos ownership CFG para las funciones ya monomorfizadas.
    let specialization_output = crate::monomorphize::specialize_functions_with_metadata(functions)
        .map_err(|messages| {
            messages
                .into_iter()
                .map(|message| verified_ir::Diagnostic {
                    function: "<monomorphization>".into(),
                    block: None,
                    instruction: None,
                    message,
                })
                .collect::<Vec<_>>()
        })?;
    functions = specialization_output.functions;
    let specializations = specialization_output.instances;

    let from_conversions = collect_from_conversions(type_facts, &functions)?;

    for index in 0..functions.len() {
        match crate::ownership_cfg::lower_function_with_conversions(
            &functions[index],
            &functions,
            &borrow_contracts,
            &from_conversions,
        ) {
            Ok(cfg) => functions[index].ownership_cfg = cfg,
            Err(messages) => {
                errors.extend(messages.into_iter().map(|message| verified_ir::Diagnostic {
                    function: functions[index].name.clone(),
                    block: None,
                    instruction: None,
                    message,
                }));
            }
        }
    }
    if !errors.is_empty() {
        errors.sort_by(|left, right| {
            (&left.function, &left.message).cmp(&(&right.function, &right.message))
        });
        errors.dedup();
        return Err(errors);
    }

    let frontend = FrontendModule {
        functions,
        declarations,
        layouts,
        borrow_contracts,
        external_calls,
        external_generics,
        from_conversions,
        specializations,
        monomorphized_instances: Vec::new(),
    };
    Ok(frontend)
}
