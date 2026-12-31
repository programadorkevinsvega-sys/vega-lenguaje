use std::collections::BTreeMap;

use super::{
    Builder, FrontendBorrowContract, FrontendFunction, OwnershipBlock, OwnershipCfg,
    OwnershipEvent, OwnershipInstruction, OwnershipOperation, OwnershipTerminator, ParamMode, Type,
    ValueId,
};

impl<'a> Builder<'a> {
    pub(super) fn new(
        function: &'a FrontendFunction,
        functions: &'a [FrontendFunction],
        borrow_contracts: &'a [FrontendBorrowContract],
        from_conversions: &'a [crate::frontend_model::FrontendFromConversion],
    ) -> Self {
        let mut builder = Self {
            function,
            functions,
            borrow_contracts,
            from_conversions,
            cfg: OwnershipCfg::default(),
            current: None,
            scopes: vec![Vec::new()],
            loops: Vec::new(),
            next_loan: 0,
            persistent_loans: Vec::new(),
            holder_loan_ids: BTreeMap::new(),
            view_origins: BTreeMap::new(),
            temporary_values: function.temporary_values.iter().copied().collect(),
            edge_cleanup_blocks: BTreeMap::new(),
            errors: Vec::new(),
        };
        let entry = builder.new_block();
        builder.cfg.entry = entry;
        builder.current = Some(entry);
        // Los parámetros empiezan inicializados en el estado de entrada
        // del verificador. No emitimos Init de nuevo: hacerlo ocultaría una
        // sobrescritura accidental de un recurso propietario ya vivo.
        for parameter in &function.params {
            if parameter.mode == ParamMode::Own {
                builder.scopes[0].push(parameter.local);
            }
        }
        builder
    }

    pub(super) fn new_block(&mut self) -> u32 {
        let id = self.cfg.blocks.len() as u32;
        self.cfg.blocks.push(OwnershipBlock {
            id,
            instructions: Vec::new(),
            terminator: OwnershipTerminator::Unreachable,
        });
        id
    }

    pub(super) fn error_conversion_for(
        &self,
        operand: ValueId,
    ) -> Option<crate::frontend_model::FrontendFromConversion> {
        let source = match &self.expression(operand)?.ty {
            Type::Vega { head, args, .. } if head == "Result" => args.get(1)?,
            _ => return None,
        };
        let destination = match &self.function.return_type {
            Type::Vega { head, args, .. } if head == "Result" => args.get(1)?,
            _ => return None,
        };
        if source == destination {
            return None;
        }
        let mut matching = self.from_conversions.iter().filter(|conversion| {
            &conversion.source == source && &conversion.destination == destination
        });
        let conversion = matching.next()?.clone();
        matching.next().is_none().then_some(conversion)
    }

    pub(super) fn emit(&mut self, event: OwnershipEvent) {
        if let Some(block) = self.current {
            self.cfg.blocks[block as usize]
                .instructions
                .push(OwnershipInstruction::Event(event));
        }
    }

    pub(super) fn emit_operation(&mut self, operation: OwnershipOperation) {
        if let Some(block) = self.current {
            self.cfg.blocks[block as usize]
                .instructions
                .push(OwnershipInstruction::Operation(operation));
        }
    }

    pub(super) fn terminate(&mut self, terminator: OwnershipTerminator) {
        if let Some(block) = self.current.take() {
            self.cfg.blocks[block as usize].terminator = terminator;
        }
    }

    pub(super) fn jump_to(&mut self, target: u32) {
        self.terminate(OwnershipTerminator::Jump(target));
    }
}
