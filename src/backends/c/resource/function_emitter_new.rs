use super::is_nominal_owned_type;
use super::list_element_type;
use super::BTreeMap;
use super::BTreeSet;
use super::FunctionEmitter;
use super::HashMap;
use super::ParamMode;
use super::ResourceSsaFunction;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn new(
        source: &'a ResourceSsaFunction,
        resource: &'a ResourceSsaFunction,
        functions: &'a HashMap<String, &'a ResourceSsaFunction>,
        symbols: &'a HashMap<String, String>,
        external_calls: &'a [String],
        external_generics: &'a [crate::resource_ir::ResourceExternalGeneric],
        layouts: &'a [crate::verified_ir::FrontendTypeLayout],
    ) -> Self {
        let mut value_slots = resource
            .owner_model
            .temporary_values
            .iter()
            .copied()
            .collect::<HashMap<_, _>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                match instruction {
                    ResourceInstruction {
                        kind:
                            ResourceInstructionKind::AllocateString {
                                value,
                                owner_slot: Some(slot),
                                ..
                            },
                        ..
                    }
                    | ResourceInstruction {
                        kind:
                            ResourceInstructionKind::Allocate {
                                value,
                                owner_slot: Some(slot),
                                kind: crate::resource_ir::ContainerKind::List,
                                ..
                            },
                        ..
                    } => {
                        value_slots.insert(*value, *slot);
                    }
                    _ => {}
                }
            }
        }
        let mut owned_values = resource
            .values
            .iter()
            .filter(|expression| {
                expression.ty.is_resource()
                    && expression.access == crate::resource_ir::ResourceAccess::Own
            })
            .map(|expression| expression.id)
            .collect::<BTreeSet<_>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                match instruction {
                    ResourceInstruction {
                        kind: ResourceInstructionKind::AssignOwner { value, .. },
                        ..
                    } => {
                        if resource.values.iter().any(|expression| {
                            expression.id == *value && expression.ty.is_resource()
                        }) {
                            owned_values.insert(*value);
                        }
                    }
                    ResourceInstruction {
                        kind: ResourceInstructionKind::Invoke { call },
                        ..
                    }
                    | ResourceInstruction {
                        kind: ResourceInstructionKind::Evaluate(call),
                        ..
                    } => {
                        if let Some(crate::resource_ir::ResourceValue {
                            kind:
                                crate::resource_ir::ResourceValueOperation::Call {
                                    arguments,
                                    argument_modes,
                                    ..
                                },
                            ..
                        }) = resource
                            .values
                            .iter()
                            .find(|expression| expression.id == *call)
                        {
                            for (argument, mode) in arguments.iter().zip(argument_modes) {
                                if *mode == ParamMode::Own
                                    && resource.values.iter().any(|expression| {
                                        expression.id == *argument && expression.ty.is_resource()
                                    })
                                {
                                    owned_values.insert(*argument);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let crate::ownership_cfg::OwnershipTerminator::Return(Some(value)) =
                &block.terminator
            {
                if resource.owner_model.return_type.is_resource() {
                    owned_values.insert(*value);
                }
            }
        }
        let mut remaining_move_events = HashMap::new();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction {
                    kind: ResourceInstructionKind::MoveOwner { place },
                    ..
                } = instruction
                {
                    *remaining_move_events.entry(place.local).or_insert(0) += 1;
                }
            }
        }
        let mut for_exits = BTreeMap::<u32, Vec<u32>>::new();
        for block in &resource.blocks {
            if let crate::ownership_cfg::OwnershipTerminator::ForNext { exit, .. } =
                &block.terminator
            {
                for_exits.entry(*exit).or_default().push(block.id);
            }
        }
        let for_struct_bindings = resource
            .blocks
            .iter()
            .filter_map(|block| {
                let crate::ownership_cfg::OwnershipTerminator::ForNext {
                    iterable,
                    pattern: crate::verified_ir::FrontendPattern::Bind(local),
                    ..
                } = &block.terminator
                else {
                    return None;
                };
                let element = resource
                    .values
                    .get(iterable.0 as usize)
                    .filter(|expression| expression.id == *iterable)
                    .and_then(|expression| list_element_type(&expression.ty))?;
                is_nominal_owned_type(element).then_some((*local, block.id))
            })
            .collect();
        let mut value_dependents = vec![Vec::new(); resource.values.len()];
        for expression in &resource.values {
            for operand in expression.kind.operands() {
                let index = operand.0 as usize;
                if resource
                    .values
                    .get(index)
                    .is_some_and(|value| value.id == operand)
                {
                    value_dependents[index].push(expression.id);
                }
            }
        }
        Self {
            source,
            resource,
            functions,
            symbols,
            expressions: resource
                .values
                .iter()
                .map(|value| (value.id, value))
                .collect(),
            emitted: BTreeSet::new(),
            executed_list_mutations: BTreeSet::new(),
            value_slots,
            value_dependents,
            owned_values,
            consumed_owned_values: BTreeSet::new(),
            pending_moves: HashMap::new(),
            deferred_return_drops: Vec::new(),
            deferred_expression_drops: Vec::new(),
            pending_pattern_reads: Vec::new(),
            completed_moves: HashMap::new(),
            remaining_move_events,
            for_exits,
            for_struct_bindings,
            next_transfer: 0,
            output: String::new(),
            external_calls,
            external_generics,
            layouts,
        }
    }
}
