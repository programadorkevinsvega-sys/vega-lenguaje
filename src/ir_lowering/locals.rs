use crate::verified_ir::{FrontendLocal, LocalId, ParamMode, Type};
use std::collections::HashMap;

use super::FunctionLowerer;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn add_local(
        &mut self,
        name: &str,
        ty: Type,
        mutable: bool,
        parameter: Option<ParamMode>,
    ) -> LocalId {
        let id = LocalId(self.locals.len() as u32);
        self.locals.push(FrontendLocal {
            id,
            name: name.to_string(),
            ty,
            mutable,
            parameter,
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), id);
        }
        id
    }

    pub(super) fn lookup_local(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }
}
