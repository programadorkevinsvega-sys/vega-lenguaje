use std::collections::{BTreeMap, BTreeSet};

use super::{verify_function_model, OwnerAction, OwnerFunction, OwnerModelError, OwnerOrigin};
use crate::verified_ir::ParamMode;

pub(crate) fn verify_module(models: &[OwnerFunction]) -> Result<(), Vec<OwnerModelError>> {
    let mut errors = Vec::new();
    let by_name: BTreeMap<_, _> = models
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect();
    let mut function_indices = BTreeSet::new();
    let mut function_names = BTreeSet::new();
    for function in models {
        if !function_names.insert(function.name.as_str()) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message: "nombre de función duplicado en el modelo de propietarios".into(),
            });
        }
        if !function_indices.insert(function.function_index) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message: format!(
                    "índice de función duplicado en el espacio de identidades: {}",
                    function.function_index
                ),
            });
        }
        if let Err(message) = verify_function_model(function) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message,
            });
        }
        for block in &function.blocks {
            for action in &block.actions {
                if let OwnerAction::TransferCall {
                    callee,
                    parameter_index,
                    argument_type,
                    call,
                    ..
                } = action
                {
                    if let Some(target) = by_name.get(callee.as_str()) {
                        if let Some(result_definition) =
                            function.definitions.iter().find(|definition| {
                                definition.origin == (OwnerOrigin::SsaValue { value: *call })
                            })
                        {
                            if target.return_type.is_resource()
                                && target.return_type != result_definition.ty
                            {
                                errors.push(OwnerModelError {
                                    function: function.name.clone(),
                                    block: Some(block.id),
                                    message: format!(
                                        "retorno de {callee} incompatible: {:?} != {:?}",
                                        target.return_type, result_definition.ty
                                    ),
                                });
                            }
                        }
                        match parameter_index {
                            Some(index) => {
                                match target.parameters.get(*index as usize) {
                                    Some((_, ParamMode::Own, target_type)) if target_type == argument_type => {}
                                    Some((_, mode, target_type)) => errors.push(OwnerModelError {
                                        function: function.name.clone(), block: Some(block.id),
                                        message: format!("transferencia own a {callee} parámetro {index} incompatible: modo {mode:?}, tipo destino {target_type:?}, tipo origen {argument_type:?}"),
                                    }),
                                    None => errors.push(OwnerModelError {
                                        function: function.name.clone(), block: Some(block.id),
                                        message: format!("transferencia own a {callee} refiere parámetro inexistente {index}"),
                                    }),
                                }
                            }
                            None => {
                                if !target.parameters.iter().any(|(_, mode, ty)| *mode == ParamMode::Own && ty == argument_type) {
                                    errors.push(OwnerModelError {
                                        function: function.name.clone(), block: Some(block.id),
                                        message: format!("transferencia own del receptor a {callee} sin parámetro own compatible"),
                                    });
                                }
                            }
                        }
                    } else if !function
                        .external_calls
                        .iter()
                        .any(|external| external == callee)
                        && !callee.starts_with("method::")
                        && !callee.starts_with("List::")
                        && !callee.starts_with("Map::")
                        && !callee.starts_with("Shared::")
                        && !callee.starts_with("Weak::")
                        && !callee.chars().next().is_some_and(char::is_uppercase)
                    {
                        errors.push(OwnerModelError {
                            function: function.name.clone(), block: Some(block.id),
                            message: format!("transferencia de propietario a destino no resuelto {callee}; falta contrato de llamada"),
                        });
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
