use super::*;
use crate::frontend_model::{ParamMode, Type, ValueId};
use std::collections::{BTreeMap, BTreeSet};

mod container_instructions;
mod owner_instructions;
mod typed_instructions;
mod value_ids;

pub(crate) fn verify(module: &ResourceSsaModule) -> Result<(), Vec<ResourceIrError>> {
    let mut errors = Vec::new();
    verify_module_metadata(module, &mut errors);
    let mut names = BTreeSet::new();
    for (function_index, function) in module.functions.iter().enumerate() {
        let mut function_errors = Vec::new();
        if !names.insert(function.name.clone()) {
            function_errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "función duplicada en Resource SSA".into(),
            });
        }
        let parameter_facts = function
            .params
            .iter()
            .filter_map(|parameter| {
                function
                    .locals
                    .get(parameter.local.0 as usize)
                    .map(|(_, ty, _)| (parameter.local, parameter.mode, ty.clone()))
            })
            .collect::<Vec<_>>();
        if function.owner_model.name != function.name
            || function.owner_model.function_index as usize != function_index
            || function.owner_model.return_type != function.return_type
            || function.owner_model.parameters != parameter_facts
            || function.owner_model.temporary_values != function.temporary_values
        {
            function_errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "firma Resource SSA no coincide con su modelo Owner autocontenido".into(),
            });
        }
        value_ids::verify_values(function, &mut function_errors);
        let mut verifier = FunctionVerifier::new(module, function, &mut function_errors);
        verifier.verify_blocks();
        drop(verifier);
        errors.extend(function_errors);
    }
    if let Err(owner_errors) = crate::owner_model::verify_module(
        &module
            .functions
            .iter()
            .map(|function| function.owner_model.clone())
            .collect::<Vec<_>>(),
    ) {
        for error in owner_errors {
            errors.push(ResourceIrError {
                function: error.function,
                message: format!("modelo de propietarios inválido: {}", error.message),
            });
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn verify_module_metadata(module: &ResourceSsaModule, errors: &mut Vec<ResourceIrError>) {
    let mut metadata_names = BTreeSet::new();
    for declaration in &module.metadata.declarations {
        if declaration.name.trim().is_empty()
            || !metadata_names.insert((declaration.kind, declaration.name.clone()))
        {
            errors.push(ResourceIrError {
                function: "<módulo>".into(),
                message: "declaración Resource vacía o duplicada".into(),
            });
        }
    }
    if module
        .metadata
        .external_calls
        .iter()
        .any(|name| name.trim().is_empty())
        || module
            .metadata
            .external_calls
            .iter()
            .collect::<BTreeSet<_>>()
            .len()
            != module.metadata.external_calls.len()
    {
        errors.push(ResourceIrError {
            function: "<módulo>".into(),
            message: "external calls Resource vacías o duplicadas".into(),
        });
    }
    if let Err(layout_errors) =
        crate::layout_contracts::verify_type_layouts(&module.metadata.layouts)
    {
        errors.extend(layout_errors.into_iter().map(|message| ResourceIrError {
            function: "<módulo>".into(),
            message: format!("layout Resource inválido: {message}"),
        }));
    }
}

struct FunctionVerifier<'module, 'errors> {
    module: &'module ResourceSsaModule,
    function: &'module ResourceSsaFunction,
    local_count: usize,
    expression_types: BTreeMap<ValueId, &'module Type>,
    allocation_ids: BTreeSet<AllocationId>,
    dynamic_ids: BTreeSet<DynamicElementId>,
    value_ids: BTreeSet<ValueId>,
    errors: &'errors mut Vec<ResourceIrError>,
}

impl<'module, 'errors> FunctionVerifier<'module, 'errors> {
    fn new(
        module: &'module ResourceSsaModule,
        function: &'module ResourceSsaFunction,
        errors: &'errors mut Vec<ResourceIrError>,
    ) -> Self {
        Self {
            module,
            function,
            local_count: function.locals.len(),
            expression_types: function
                .values
                .iter()
                .map(|value| (value.id, &value.ty))
                .collect(),
            allocation_ids: BTreeSet::new(),
            dynamic_ids: BTreeSet::new(),
            value_ids: BTreeSet::new(),
            errors,
        }
    }

    fn verify_blocks(&mut self) {
        for (block_index, block) in self.function.blocks.iter().enumerate() {
            if block.id as usize != block_index {
                self.errors.push(ResourceIrError {
                    function: self.function.name.clone(),
                    message: "bloques Resource SSA fuera de orden".into(),
                });
            }
            for instruction in &block.instructions {
                if instruction.result.is_some() {
                    self.errors.push(ResourceIrError {
                        function: self.function.name.clone(),
                        message: "una instrucción Resource SSA no puede producir un valor directo"
                            .into(),
                    });
                    continue;
                }
                typed_instructions::verify_typed(self, instruction);
                container_instructions::verify_container(self, instruction);
                owner_instructions::verify_owner(self, instruction);
            }
        }
        if self.function.entry as usize >= self.function.blocks.len()
            && !self.function.blocks.is_empty()
        {
            self.errors.push(ResourceIrError {
                function: self.function.name.clone(),
                message: "bloque de entrada Resource SSA inexistente".into(),
            });
        }
    }
}
