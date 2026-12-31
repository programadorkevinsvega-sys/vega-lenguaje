use std::collections::{BTreeMap, BTreeSet};

use super::lower_owner_events::{lower_owner_event_actions, LowerOwnerEventContext};
use super::lower_owner_operation_dispatch::{
    lower_owner_operation_actions, LowerOwnerOperationContext,
};
use super::{
    collect_block_deferred_transfers, is_owned_value, location_for_value, OwnerAction, OwnerBlock,
    OwnerDefinition, OwnerId, OwnerLocation, OwnerOrigin,
};
use crate::ownership_cfg::{LoanId, OwnershipTerminator};
use crate::verified_ir::{FrontendFunction, FrontendTypeLayout, ParamMode};

pub(super) fn lower_owner_blocks(
    function: &FrontendFunction,
    function_index: u32,
    layouts: &[FrontendTypeLayout],
    init_owners: &BTreeMap<(u32, usize), OwnerId>,
    tracked_locations: &BTreeSet<OwnerLocation>,
    tracked_loans: &BTreeSet<LoanId>,
    definitions: &[OwnerDefinition],
) -> Result<Vec<OwnerBlock>, String> {
    let mut blocks = Vec::with_capacity(function.ownership_cfg.blocks.len());
    for block in &function.ownership_cfg.blocks {
        let deferred_transfer_locations = collect_block_deferred_transfers(function, block)?;
        let mut payloads_emitted = BTreeSet::new();
        let mut actions = Vec::new();
        if block.id == function.ownership_cfg.entry {
            for parameter in &function.params {
                if parameter.mode == ParamMode::Own {
                    if let Some(definition) = definitions.iter().find(|definition| {
                        definition.origin
                            == (OwnerOrigin::OwnParameter {
                                local: parameter.local,
                            })
                    }) {
                        actions.push(OwnerAction::AcquireParameter {
                            owner: definition.id,
                            local: parameter.local,
                        });
                    }
                }
            }
        }

        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            match instruction {
                crate::ownership_cfg::OwnershipInstruction::Event(event) => {
                    let mut event_context = LowerOwnerEventContext {
                        function,
                        function_index,
                        layouts,
                        block,
                        instruction_index,
                        init_owners,
                        tracked_locations,
                        tracked_loans,
                        deferred_transfer_locations: &deferred_transfer_locations,
                        payloads_emitted: &mut payloads_emitted,
                        actions: &mut actions,
                        definitions,
                    };
                    lower_owner_event_actions(&mut event_context, event)?
                }
                crate::ownership_cfg::OwnershipInstruction::Operation(operation) => {
                    let mut operation_context = LowerOwnerOperationContext {
                        function,
                        function_index,
                        layouts,
                        block,
                        payloads_emitted: &mut payloads_emitted,
                        actions: &mut actions,
                    };
                    lower_owner_operation_actions(&mut operation_context, operation)?
                }
            }
        }

        match &block.terminator {
            OwnershipTerminator::Return(Some(value))
                if is_owned_value(function, *value)
                    && !actions.iter().any(|action| matches!(action, OwnerAction::Return { value: returned, .. } if returned == value)) =>
            {
                actions.push(OwnerAction::Return { source: location_for_value(function, *value)?, value: *value });
            }
            OwnershipTerminator::Propagate { operand, .. }
                if is_owned_value(function, *operand)
                    && !actions.iter().any(|action| matches!(action, OwnerAction::Propagate { operand: propagated, .. } if propagated == operand)) =>
            {
                actions.push(OwnerAction::Propagate { source: location_for_value(function, *operand)?, operand: *operand });
            }
            _ => {}
        }
        blocks.push(OwnerBlock {
            id: block.id,
            actions,
            terminator: block.terminator.clone(),
        });
    }

    Ok(blocks)
}
