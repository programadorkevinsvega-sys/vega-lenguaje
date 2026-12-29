impl<'a> FunctionLowerer<'a> {
    fn new(
        source: &'a FnDecl,
        label: String,
        owner_type: Option<&'a TypeRef>,
        type_facts: &'a TypeFacts,
        ownership_facts: &'a OwnershipFacts,
        copy_types: &'a HashSet<String>,
        module_names: &HashSet<String>,
    ) -> Self {
        let mut copy_generics = HashSet::new();
        for generic in &source.generics {
            if generic.bounds.iter().any(|bound| bound.name == "Copy") {
                copy_generics.insert(generic.name.clone());
            }
        }
        Self {
            source,
            label,
            owner_type,
            type_facts,
            ownership_facts,
            copy_types,
            module_names: module_names.clone(),
            copy_generics,
            scopes: vec![HashMap::new()],
            locals: Vec::new(),
            params: Vec::new(),
            expressions: Vec::new(),
            temporary_values: Vec::new(),
            expression_origins: HashMap::new(),
            loop_depth: 0,
            errors: Vec::new(),
        }
    }

    fn lower(mut self) -> Result<FrontendFunction, Vec<verified_ir::Diagnostic>> {
        let source_body = self.source.body.clone().unwrap_or_default();
        if let Some(original_body) = self.source.body.as_deref() {
            register_statement_expr_pairs(
                original_body,
                &source_body,
                &mut self.expression_origins,
            );
        }
        let mut return_type = self
            .source
            .ret
            .as_ref()
            .map(|ty| self.type_ref(ty))
            .unwrap_or(Type::Unit);
        if let Some(kind) = self.type_facts.return_kinds.get(&self.label).copied() {
            return_type = Self::with_ownership_kind(return_type, kind);
        }
        let return_origin = self.source.from.clone();

        for parameter in &self.source.params {
            let ty = match &parameter.ty {
                Some(ty) => self.type_ref(ty),
                None if parameter.name == "self" => self
                    .owner_type
                    .map(|ty| self.type_ref(ty))
                    .unwrap_or_else(|| Type::Unknown("Self".into())),
                None => Type::Unknown(format!("parámetro {}", parameter.name)),
            };
            let ty = self.binding_type(&parameter.name, ty);
            let mode = param_mode(parameter.mode);
            let local = self.add_local(
                &parameter.name,
                ty,
                parameter.mode != Mode::Read,
                Some(mode),
            );
            self.params.push(FrontendParameter { local, mode });
        }

        let body = self.lower_statements_with_tail(&source_body, false, return_type != Type::Unit);
        if !self.errors.is_empty() {
            return Err(self.errors);
        }

        if !self.ownership_facts.checked_functions.contains(&self.label) {
            return Err(vec![self.diagnostic(
                "el frontend no entregó un hecho de verificación de ownership para esta función",
            )]);
        }

        Ok(FrontendFunction {
            name: self.label,
            params: self.params,
            generic_params: self
                .source
                .generics
                .iter()
                .map(|generic| generic.name.clone())
                .collect(),
            generic_bounds: self
                .source
                .generics
                .iter()
                .map(|generic| {
                    (
                        generic.name.clone(),
                        generic
                            .bounds
                            .iter()
                            .map(|bound| bound.name.clone())
                            .collect(),
                    )
                })
                .collect(),
            attributes: self
                .source
                .attrs
                .iter()
                .map(|attribute| (attribute.name.clone(), attribute.args.clone()))
                .collect(),
            is_async: self.source.is_async,
            return_type,
            return_origin,
            locals: self.locals,
            expressions: self.expressions,
            temporary_values: self.temporary_values,
            body,
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        })
    }

    fn diagnostic(&self, message: impl Into<String>) -> verified_ir::Diagnostic {
        verified_ir::Diagnostic {
            function: self.label.clone(),
            block: None,
            instruction: None,
            message: message.into(),
        }
    }
}
