use super::{
    Builder, FrontendExpression, FrontendExpressionKind, PlacePath, Projection, Type, ValueId,
};

impl<'a> Builder<'a> {
    pub(super) fn borrow_origin(&self, id: ValueId) -> Option<PlacePath> {
        let expression = self.expression(id)?;
        match &expression.kind {
            FrontendExpressionKind::Local(local) => match self.view_origins.get(local) {
                Some(origins) if origins.len() == 1 => origins.iter().next().cloned(),
                Some(_) => None,
                None => Some(PlacePath::root(*local)),
            },
            FrontendExpressionKind::Field { .. } => self.place_of(id),
            FrontendExpressionKind::Index { .. } => self.place_of(id),
            FrontendExpressionKind::Try(inner) => self.borrow_origin(*inner),
            FrontendExpressionKind::Call {
                callee, arguments, ..
            } => {
                let target = match callee {
                    crate::frontend_model::FrontendCallable::Named(name) => name.clone(),
                    crate::frontend_model::FrontendCallable::Method { receiver, name } => {
                        let head =
                            self.expression(*receiver)
                                .and_then(|receiver| match &receiver.ty {
                                    Type::Vega { head, .. } => Some(head.clone()),
                                    _ => None,
                                })?;
                        format!("{head}.{name}")
                    }
                    crate::frontend_model::FrontendCallable::Value(_) => return None,
                };
                if let Some(target_function) = self
                    .functions
                    .iter()
                    .find(|function| function.name == target)
                {
                    let source = target_function.return_origin.as_deref()?;
                    if source == "self" {
                        if let crate::frontend_model::FrontendCallable::Method {
                            receiver, ..
                        } = callee
                        {
                            return self
                                .place_of(*receiver)
                                .or_else(|| self.borrow_origin(*receiver));
                        }
                        return None;
                    }
                    let parameter_index = target_function.params.iter().position(|parameter| {
                        target_function
                            .locals
                            .get(parameter.local.0 as usize)
                            .is_some_and(|local| local.name == source)
                    })?;
                    let argument_index = target_function
                        .params
                        .iter()
                        .take(parameter_index)
                        .filter(|parameter| {
                            target_function
                                .locals
                                .get(parameter.local.0 as usize)
                                .is_some_and(|local| local.name != "self")
                        })
                        .count();
                    let argument = arguments.get(argument_index)?;
                    return self
                        .place_of(*argument)
                        .or_else(|| self.borrow_origin(*argument));
                }

                let contract = self
                    .borrow_contracts
                    .iter()
                    .find(|contract| contract.callee == target)?;
                let source = contract.return_origin.as_str();
                if source == "self" {
                    if let crate::frontend_model::FrontendCallable::Method { receiver, .. } = callee
                    {
                        return self
                            .place_of(*receiver)
                            .or_else(|| self.borrow_origin(*receiver));
                    }
                    return None;
                }
                let parameter_index = contract
                    .params
                    .iter()
                    .position(|parameter| parameter == source)?;
                let argument_index = contract
                    .params
                    .iter()
                    .take(parameter_index)
                    .filter(|parameter| parameter.as_str() != "self")
                    .count();
                let argument = arguments.get(argument_index)?;
                self.place_of(*argument)
                    .or_else(|| self.borrow_origin(*argument))
            }
            _ => None,
        }
    }

    pub(super) fn expression(&self, id: ValueId) -> Option<&FrontendExpression> {
        self.function
            .expressions
            .get(id.0 as usize)
            .filter(|expression| expression.id == id)
    }

    pub(super) fn place_of(&self, id: ValueId) -> Option<PlacePath> {
        let expression = self.expression(id)?;
        match &expression.kind {
            FrontendExpressionKind::Local(local) => Some(PlacePath::root(*local)),
            FrontendExpressionKind::Field { base, name } => self
                .place_of(*base)
                .map(|place| place.project(Projection::Field(name.clone()))),
            FrontendExpressionKind::Index { base, .. } => self
                .place_of(*base)
                .map(|place| place.project(Projection::DynamicIndex)),
            _ => self.temporary_values.get(&id).copied().map(PlacePath::root),
        }
    }
}
