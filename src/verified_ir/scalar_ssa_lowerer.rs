pub(crate) struct ScalarSsaLowerer<'a> {
    source: &'a FrontendFunction,
    next_value: u32,
    value_types: BTreeMap<ValueId, Type>,
    errors: Vec<Diagnostic>,
}

impl<'a> ScalarSsaLowerer<'a> {
    pub(crate) fn new(source: &'a FrontendFunction) -> Self {
        Self {
            source,
            next_value: 0,
            value_types: BTreeMap::new(),
            errors: Vec::new(),
        }
    }

    fn error(
        &mut self,
        block: Option<BlockId>,
        instruction: Option<usize>,
        message: impl Into<String>,
    ) {
        self.errors.push(Diagnostic {
            function: self.source.name.clone(),
            block,
            instruction,
            message: message.into(),
        });
    }

    pub(crate) fn lower(mut self) -> Result<Function, Vec<Diagnostic>> {
        if !self.source.ownership_checked {
            self.error(None, None, "function has no verified ownership fact");
        }
        if !self.source.generic_params.is_empty() || !self.source.generic_bounds.is_empty() {
            self.error(
                None,
                None,
                "generic function reached scalar SSA without specialization",
            );
        }
        if self.source.is_async {
            self.error(None, None, "async function requires state-machine lowering");
        }
        if !self.source.attributes.is_empty() {
            self.error(
                None,
                None,
                "function attributes have no scalar SSA representation",
            );
        }
        if self.source.return_origin.is_some() {
            self.error(
                None,
                None,
                "borrowed return requires provenance-aware low-level IR",
            );
        }
        if !matches!(
            self.source.return_type,
            Type::Unit | Type::Bool | Type::I64 | Type::F64
        ) {
            self.error(
                None,
                None,
                format!(
                    "unsupported scalar SSA return type {:?}",
                    self.source.return_type
                ),
            );
        }

        let mut locals = Vec::with_capacity(self.source.locals.len());
        for local in &self.source.locals {
            if !matches!(local.ty, Type::I64 | Type::Bool | Type::F64) {
                self.error(
                    None,
                    None,
                    format!(
                        "local '{}' has no scalar SSA representation: {:?}",
                        local.name, local.ty
                    ),
                );
            }
            locals.push(LocalDecl {
                name: local.name.clone(),
                ty: local.ty.clone(),
                mutable: local.mutable,
            });
        }

        let mut params = Vec::with_capacity(self.source.params.len());
        for parameter in &self.source.params {
            if parameter.mode != ParamMode::Read {
                self.error(
                    None,
                    None,
                    format!(
                        "parameter LocalId {} uses {:?}; scalar SSA currently requires read",
                        parameter.local.0, parameter.mode
                    ),
                );
            }
            params.push(Parameter {
                local: parameter.local,
                mode: parameter.mode,
            });
        }

        if self.source.ownership_cfg.blocks.is_empty() {
            self.error(None, None, "function has no ownership CFG");
        }

        let mut blocks = Vec::with_capacity(self.source.ownership_cfg.blocks.len());
        for source_block in &self.source.ownership_cfg.blocks {
            let mut instructions = Vec::new();
            let mut cache = BTreeMap::<ValueId, Option<ValueId>>::new();

            for (index, source_instruction) in source_block.instructions.iter().enumerate() {
                match source_instruction {
                    crate::ownership_cfg::OwnershipInstruction::Event(event) => {
                        self.lower_event(source_block.id, index, event);
                    }
                    crate::ownership_cfg::OwnershipInstruction::Operation(operation) => {
                        self.lower_operation(
                            source_block.id,
                            index,
                            operation,
                            &mut instructions,
                            &mut cache,
                        );
                    }
                }
            }

            let terminator = self.lower_terminator(
                source_block.id,
                &source_block.terminator,
                &mut instructions,
                &mut cache,
            );
            blocks.push(BasicBlock {
                id: BlockId(source_block.id),
                instructions,
                terminator,
            });
        }

        if !self.errors.is_empty() {
            self.errors.sort_by(|left, right| {
                (left.block, left.instruction, &left.message).cmp(&(
                    right.block,
                    right.instruction,
                    &right.message,
                ))
            });
            self.errors.dedup();
            return Err(self.errors);
        }

        Ok(Function {
            name: self.source.name.clone(),
            params,
            return_type: self.source.return_type.clone(),
            locals,
            entry: BlockId(self.source.ownership_cfg.entry),
            blocks,
        })
    }

    fn lower_event(
        &mut self,
        block: u32,
        index: usize,
        event: &crate::ownership_cfg::OwnershipEvent,
    ) {
        use crate::ownership_cfg::OwnershipEvent as Event;
        match event {
            Event::Init { place } | Event::Read { place } => {
                if !place.projections.is_empty() {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "projected place is outside scalar SSA",
                    );
                }
            }
            Event::Move { place } => {
                let Some(local) = self.source.locals.get(place.local.0 as usize) else {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "Move references a missing local",
                    );
                    return;
                };
                if !local.ty.is_copy() || !place.projections.is_empty() {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "Move of a non-Copy/projected place is outside scalar SSA",
                    );
                }
            }
            Event::Drop { place, ty } => {
                if ty.is_resource() || !place.projections.is_empty() {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "owner Drop requires low-level Drop glue",
                    );
                }
            }
            Event::BorrowShared { .. }
            | Event::BorrowMut { .. }
            | Event::EndBorrow { .. }
            | Event::EndBorrowIfActive { .. }
            | Event::AssumeVariant { .. } => {
                self.error(
                    Some(BlockId(block)),
                    Some(index),
                    format!("ownership event {:?} has no scalar SSA lowering", event),
                );
            }
        }
    }

    fn lower_operation(
        &mut self,
        block: u32,
        index: usize,
        operation: &crate::ownership_cfg::OwnershipOperation,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) {
        use crate::ownership_cfg::OwnershipOperation as Op;
        match operation {
            Op::Declare { local, value } | Op::AssignLocal { local, value } => {
                let Some(value) = self.lower_expression(block, Some(index), *value, output, cache)
                else {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "scalar binding has no value",
                    );
                    return;
                };
                output.push(Instruction {
                    result: None,
                    kind: InstructionKind::Store {
                        local: *local,
                        value,
                    },
                });
            }
            Op::Evaluate(value) => {
                self.lower_expression(block, Some(index), *value, output, cache);
            }
            Op::Invoke { .. } => {
                // The concrete Call is materialized at its value-use operation.
            }
            Op::BindPattern { .. } => {
                // Resource/owner lowering carries this transfer; scalar SSA has no payload slot.
            }
            Op::AssignPlace { .. } => {
                self.error(
                    Some(BlockId(block)),
                    Some(index),
                    "AssignPlace requires projected-place lowering",
                );
            }
        }
    }
}
#[path = "scalar_expression_lowering.rs"]
mod scalar_expression_lowering;
#[path = "scalar_terminator_lowering.rs"]
mod scalar_terminator_lowering;
use super::super::Function;
use super::super::{
    BasicBlock, BlockId, Diagnostic, FrontendFunction, Instruction, InstructionKind, LocalDecl,
    ParamMode, Parameter, Type, ValueId,
};
use std::collections::BTreeMap;
