use crate::typeck::VarKind;
use crate::verified_ir::ValueOwnership;
use crate::verified_ir::{FrontendExpression, Type, ValueId};

use super::FunctionLowerer;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn local_type_from_facts(&self, name: &str) -> Type {
        let key = (self.label.clone(), name.to_string());
        if let Some(ty) = self.type_facts.variable_types.get(&key) {
            let checked = self.checked_type(ty);
            return match self.type_facts.kinds.get(&key).copied() {
                Some(kind) => Self::with_ownership_kind(checked, kind),
                None => checked,
            };
        }
        let Some(head) = self.type_facts.heads.get(&key) else {
            return Type::Unknown(format!("patrón {name}"));
        };
        if head == "?" {
            return Type::Unknown(format!("patrón {name}"));
        }
        match self.type_facts.kinds.get(&key).copied() {
            Some(VarKind::Copy) => Type::Vega {
                head: head.clone(),
                args: Vec::new(),
                ownership: ValueOwnership::Copy,
            },
            Some(VarKind::Owned) => Type::Vega {
                head: head.clone(),
                args: Vec::new(),
                ownership: ValueOwnership::Owned,
            },
            Some(VarKind::Unknown) | None => Type::Unknown(format!("patrón {name}")),
        }
    }

    pub(super) fn expression_ir(&self, id: ValueId) -> Option<&FrontendExpression> {
        self.expressions.get(id.0 as usize)
    }
}
