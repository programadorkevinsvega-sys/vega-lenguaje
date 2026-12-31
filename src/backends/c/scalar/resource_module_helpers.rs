use crate::resource_ir::ResourceSsaModule;

pub(super) fn has_string_resources(resources: &ResourceSsaModule) -> bool {
    let has_string_allocations = resources.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    crate::resource_ir::ResourceInstruction {
                        kind: crate::resource_ir::ResourceInstructionKind::AllocateString { .. },
                        ..
                    }
                )
            })
        })
    });
    has_string_allocations
        || resources.functions.iter().any(|function| {
            function.owner_model.return_type == crate::verified_ir::Type::String
                || function
                    .locals
                    .iter()
                    .any(|(_, ty, _)| *ty == crate::verified_ir::Type::String)
        })
}
