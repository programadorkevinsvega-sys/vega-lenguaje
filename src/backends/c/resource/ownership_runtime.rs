use super::c_owned_drop;
use super::err;
use super::local_name;
use super::BTreeSet;
use super::FunctionEmitter;
use super::Result;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn value_returns_from_local(
        &self,
        value: ValueId,
        local: crate::verified_ir::LocalId,
    ) -> bool {
        let Ok(expression) = self.expression(value) else {
            return false;
        };
        if !expression.ty.is_resource() {
            return false;
        }
        match &expression.kind {
            crate::resource_ir::ResourceValueOperation::Local(source) => *source == local,
            _ => self.value_slots.get(&value).copied() == Some(local),
        }
    }

    pub(super) fn value_uses_local(
        &self,
        value: ValueId,
        local: crate::verified_ir::LocalId,
        seen: &mut BTreeSet<ValueId>,
    ) -> bool {
        let mut pending = vec![value];
        while let Some(current) = pending.pop() {
            if self.value_slots.get(&current).copied() == Some(local) {
                return true;
            }
            if !seen.insert(current) {
                continue;
            }
            let Ok(expression) = self.expression(current) else {
                continue;
            };
            if let crate::resource_ir::ResourceValueOperation::Local(found) = expression.kind {
                if found == local {
                    return true;
                }
            } else {
                pending.extend(expression.kind.operands());
            }
        }
        false
    }

    pub(super) fn values_using_local(
        &self,
        local: crate::verified_ir::LocalId,
    ) -> BTreeSet<ValueId> {
        let mut pending = self
            .resource
            .values
            .iter()
            .filter(|value| {
                self.value_slots.get(&value.id) == Some(&local)
                    || matches!(
                        &value.kind,
                        crate::resource_ir::ResourceValueOperation::Local(found)
                            if *found == local
                    )
            })
            .map(|value| value.id)
            .collect::<Vec<_>>();
        let mut uses = BTreeSet::new();
        while let Some(value) = pending.pop() {
            if !uses.insert(value) {
                continue;
            }
            if let Some(dependents) = self.value_dependents.get(value.0 as usize) {
                pending.extend(dependents.iter().copied());
            }
        }
        uses
    }

    pub(super) fn emit_deferred_return_drops(&mut self) -> Result<()> {
        for (local, ty) in std::mem::take(&mut self.deferred_return_drops) {
            let drop = c_owned_drop(&ty).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("Drop de retorno diferido sin soporte C: {:?}", ty),
                )
            })?;
            self.output
                .push_str(&format!("    {}(&{});\n", drop, local_name(local)));
        }
        Ok(())
    }

    pub(super) fn emit_deferred_expression_drops(&mut self, value: ValueId) -> Result<()> {
        let mut pending = Vec::new();
        for (consumer, local, ty) in std::mem::take(&mut self.deferred_expression_drops) {
            if consumer == value {
                let drop = c_owned_drop(&ty).ok_or_else(|| {
                    err(
                        &self.source.name,
                        format!("Drop de temporal diferido sin soporte C: {:?}", ty),
                    )
                })?;
                self.output
                    .push_str(&format!("    {}(&{});\n", drop, local_name(local)));
            } else {
                pending.push((consumer, local, ty));
            }
        }
        self.deferred_expression_drops = pending;
        Ok(())
    }

    pub(super) fn emit_terminator(
        &mut self,
        block_id: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        match terminator {
            Term::Jump(target) => {
                if let Some(headers) = self.for_exits.get(target) {
                    for header in headers {
                        self.output.push_str(&format!(
                            "    for_started_{} = false;\n    for_index_{} = 0;\n",
                            header, header
                        ));
                    }
                }
                self.output
                    .push_str(&format!("    goto vega_block_{};\n", target));
            }
            Term::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.emit_expression(*condition)?;
                self.output.push_str(&format!(
                    "    if (ssa_{}) goto vega_block_{}; else goto vega_block_{};\n",
                    condition.0, then_block, else_block
                ));
            }
            Term::Match { .. } => self.emit_match_terminator(terminator)?,
            Term::ForNext { .. } => self.emit_for_next_terminator(block_id, terminator)?,
            Term::Try { .. } => self.emit_try_terminator(block_id, terminator)?,
            Term::Propagate { .. } => self.emit_propagate_terminator(block_id, terminator)?,
            Term::Return(_) => self.emit_return_terminator(block_id, terminator)?,
            Term::Unreachable => self.output.push_str("    __builtin_unreachable();\n"),
        }
        Ok(())
    }
}
