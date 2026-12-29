use super::*;

pub fn lower_to_low_level(
    module: &ResourceSsaModule,
) -> crate::verified_ir::ResourceLowLevelModule {
    use crate::verified_ir::{
        Instruction, ResourceLowLevelBlock, ResourceLowLevelFunction, ResourceLowLevelModule,
    };

    ResourceLowLevelModule {
        metadata: module.metadata.clone(),
        functions: module
            .functions
            .iter()
            .map(|function| ResourceLowLevelFunction {
                name: function.name.clone(),
                params: function.params.clone(),
                generic_params: function.generic_params.clone(),
                generic_bounds: function.generic_bounds.clone(),
                attributes: function.attributes.clone(),
                is_async: function.is_async,
                return_type: function.return_type.clone(),
                return_origin: function.return_origin.clone(),
                owner_model: function.owner_model.clone(),
                locals: function.locals.clone(),
                values: function.values.clone(),
                temporary_values: function.temporary_values.clone(),
                entry: crate::verified_ir::BlockId(function.entry),
                blocks: function
                    .blocks
                    .iter()
                    .map(|block| ResourceLowLevelBlock {
                        id: crate::verified_ir::BlockId(block.id),
                        instructions: block
                            .instructions
                            .iter()
                            .cloned()
                            .map(|operation| Instruction {
                                result: None,
                                kind: operation,
                            })
                            .collect(),
                        terminator: block.terminator.clone(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Reconstructs the resource operation stream from the verified low-level
/// resource CFG. Used by emitters so the checked low-level form is their
/// operation source; any non-resource instruction is rejected.
pub fn from_low_level(
    module: &crate::verified_ir::ResourceLowLevelModule,
) -> Result<ResourceSsaModule, String> {
    module
        .functions
        .iter()
        .map(|function| {
            let blocks = function
                .blocks
                .iter()
                .map(|block| {
                    let instructions = block
                        .instructions
                        .iter()
                        .map(|instruction| match &instruction.kind {
                            operation
                                if operation.is_resource_operation()
                                    && instruction.result.is_none() =>
                            {
                                Ok(operation.clone())
                            }
                            _ => Err(format!(
                                "{}: instrucción no Resource en CFG de recursos",
                                function.name
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(ResourceBlock {
                        id: block.id.0,
                        instructions,
                        terminator: block.terminator.clone(),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(ResourceSsaFunction {
                name: function.name.clone(),
                params: function.params.clone(),
                generic_params: function.generic_params.clone(),
                generic_bounds: function.generic_bounds.clone(),
                attributes: function.attributes.clone(),
                is_async: function.is_async,
                return_type: function.return_type.clone(),
                return_origin: function.return_origin.clone(),
                owner_model: function.owner_model.clone(),
                locals: function.locals.clone(),
                values: function.values.clone(),
                temporary_values: function.temporary_values.clone(),
                blocks,
                entry: function.entry.0,
            })
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|functions| ResourceSsaModule {
            functions,
            metadata: module.metadata.clone(),
        })
}
