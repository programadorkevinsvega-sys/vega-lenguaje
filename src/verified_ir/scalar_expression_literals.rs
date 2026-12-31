use super::super::super::super::{
    Constant, Instruction, InstructionKind, LocalId, Type, ValueDef, ValueId,
};
use super::ScalarSsaLowerer;

impl<'a> ScalarSsaLowerer<'a> {
    pub(super) fn lower_literal(
        &mut self,
        output: &mut Vec<Instruction>,
        ty: Type,
        value: Constant,
    ) -> Option<ValueId> {
        self.emit_value(output, ty, InstructionKind::Const { value })
    }

    pub(super) fn lower_local(
        &mut self,
        output: &mut Vec<Instruction>,
        ty: Type,
        local: LocalId,
    ) -> Option<ValueId> {
        self.emit_value(output, ty, InstructionKind::LoadCopy { local })
    }

    pub(super) fn emit_value(
        &mut self,
        output: &mut Vec<Instruction>,
        ty: Type,
        kind: InstructionKind,
    ) -> Option<ValueId> {
        let id = ValueId(self.next_value);
        let Some(next) = self.next_value.checked_add(1) else {
            self.error(None, None, "SSA ValueId space exhausted");
            return None;
        };
        self.next_value = next;
        self.value_types.insert(id, ty.clone());
        output.push(Instruction {
            result: Some(ValueDef { id, ty }),
            kind,
        });
        Some(id)
    }
}
