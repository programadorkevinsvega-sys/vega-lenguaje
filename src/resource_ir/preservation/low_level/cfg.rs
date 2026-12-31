use crate::ownership_cfg::OwnershipTerminator;
use crate::resource_ir::{
    ResourceInstructionKind, ResourceIrError, ResourceLowLevelBlock, ResourceLowLevelFunction,
    ResourceSsaFunction,
};
use std::collections::BTreeMap;

pub(super) fn verify(
    source: &ResourceSsaFunction,
    lowered: &ResourceLowLevelFunction,
    errors: &mut Vec<ResourceIrError>,
) {
    let mut blocks = BTreeMap::new();
    for block in &lowered.blocks {
        if blocks.insert(block.id.0, block).is_some() {
            report(
                source,
                format!("BlockId {} está duplicado", block.id.0),
                errors,
            );
        }
    }
    for block in &source.blocks {
        match blocks.get(&block.id) {
            Some(low_block) => verify_block(source, block, low_block, errors),
            None => report(
                source,
                format!("BlockId {} o una ruta CFG desapareció", block.id),
                errors,
            ),
        }
    }
    for block in &lowered.blocks {
        if !source
            .blocks
            .iter()
            .any(|source_block| source_block.id == block.id.0)
        {
            report(
                source,
                format!("BlockId {} no tiene origen Resource SSA", block.id.0),
                errors,
            );
        }
    }
}

fn verify_block(
    source: &ResourceSsaFunction,
    resource: &crate::resource_ir::ResourceBlock,
    low_level: &ResourceLowLevelBlock,
    errors: &mut Vec<ResourceIrError>,
) {
    if low_level.instructions.len() != resource.instructions.len() {
        let index = resource
            .instructions
            .len()
            .min(low_level.instructions.len());
        let obligation = resource
            .instructions
            .get(index)
            .map(|instruction| instruction_obligation(&instruction.kind))
            .or_else(|| {
                low_level
                    .instructions
                    .get(index)
                    .map(|instruction| instruction_obligation(&instruction.kind))
            })
            .unwrap_or("secuencia de instrucciones");
        report(
            source,
            format!(
                "BlockId {} instrucción {index}: {obligation}; se omitió o añadió una operación",
                resource.id
            ),
            errors,
        );
    }
    for (index, (resource_instruction, low_instruction)) in resource
        .instructions
        .iter()
        .zip(&low_level.instructions)
        .enumerate()
    {
        if resource_instruction == low_instruction {
            continue;
        }
        let obligation = if resource_instruction.result != low_instruction.result {
            "definición ValueId y tipo de resultado"
        } else {
            instruction_obligation(&resource_instruction.kind)
        };
        report(
            source,
            format!(
                "BlockId {} instrucción {index}: {obligation} difiere",
                resource.id
            ),
            errors,
        );
    }
    if resource.terminator != low_level.terminator {
        report(
            source,
            format!(
                "BlockId {}: {} y sus sucesores CFG difieren",
                resource.id,
                terminator_obligation(&resource.terminator)
            ),
            errors,
        );
    }
}

fn instruction_obligation(kind: &ResourceInstructionKind) -> &'static str {
    match kind {
        ResourceInstructionKind::MoveOwner { .. } => "movimiento de propiedad",
        ResourceInstructionKind::AssignOwner { .. } => "transferencia de propiedad",
        ResourceInstructionKind::DropOwner { .. } => "Drop/liberación de recurso",
        ResourceInstructionKind::BorrowOwner { .. }
        | ResourceInstructionKind::EndResourceBorrow { .. } => "préstamo y duración",
        ResourceInstructionKind::Allocate { .. }
        | ResourceInstructionKind::AllocateString { .. } => "asignación e identidad de memoria",
        ResourceInstructionKind::ListInsert { .. }
        | ResourceInstructionKind::ListClone { .. }
        | ResourceInstructionKind::ListMutate { .. }
        | ResourceInstructionKind::MapInsert { .. }
        | ResourceInstructionKind::MapClone { .. }
        | ResourceInstructionKind::MapMutate { .. } => "operación/identidad de colección",
        _ => "operación Resource y efectos de memoria",
    }
}

fn terminator_obligation(terminator: &OwnershipTerminator) -> &'static str {
    match terminator {
        OwnershipTerminator::Branch { .. } => "rama",
        OwnershipTerminator::Try { .. } => "rutas de éxito/error de Result/Option",
        OwnershipTerminator::Propagate { .. } => "propagación Result/Option y limpieza",
        OwnershipTerminator::Return(_) => "retorno",
        OwnershipTerminator::Match { .. } => "selección de variantes",
        OwnershipTerminator::ForNext { .. } => "iteración",
        OwnershipTerminator::Jump(_) => "transición",
        OwnershipTerminator::Unreachable => "terminación inalcanzable",
    }
}

fn report(source: &ResourceSsaFunction, obligation: String, errors: &mut Vec<ResourceIrError>) {
    errors.push(ResourceIrError {
        function: source.name.clone(),
        message: format!("Resource low-level no corresponde: {obligation}"),
    });
}
