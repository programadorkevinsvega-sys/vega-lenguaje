    fn local(id: u32, name: &str, ty: Type, parameter: Option<ParamMode>) -> FrontendLocal {
        FrontendLocal {
            id: LocalId(id),
            name: name.into(),
            ty,
            mutable: true,
            parameter,
        }
    }

    fn function(
        name: &str,
        params: Vec<FrontendParameter>,
        return_type: Type,
        locals: Vec<FrontendLocal>,
        expressions: Vec<FrontendExpression>,
        body: Vec<FrontendStatement>,
        temporary_values: Vec<(ValueId, LocalId)>,
    ) -> FrontendFunction {
        FrontendFunction {
            name: name.into(),
            params,
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type,
            return_origin: None,
            locals,
            expressions,
            temporary_values,
            body,
            ownership_cfg: OwnershipCfg::default(),
            ownership_checked: true,
        }
    }

    fn local_owner_expression(id: u32, local: u32) -> FrontendExpression {
        FrontendExpression {
            id: ValueId(id),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Local(LocalId(local)),
        }
    }

    fn lower_all(mut functions: Vec<FrontendFunction>) -> Vec<FrontendFunction> {
        let signatures = functions.clone();
        for function in &mut functions {
            function.ownership_cfg = ownership_cfg::lower_function(function, &signatures, &[])
                .expect("CFG ownership válido");
        }
        functions
    }

    fn module(functions: Vec<FrontendFunction>) -> FrontendModule {
        FrontendModule {
            functions,
            declarations: Vec::new(),
            layouts: vec![token_layout()],
            borrow_contracts: Vec::new(),
            external_calls: Vec::new(),
            external_generics: Vec::new(),
            from_conversions: Vec::new(),
            monomorphized_instances: Vec::new(),
        }
    }

    fn selected_paths(functions: &[FrontendFunction]) -> DropProgramPaths {
        functions
            .iter()
            .map(|function| {
                assert_eq!(function.ownership_cfg.blocks.len(), 1);
                (function.name.clone(), vec![function.ownership_cfg.entry])
            })
            .collect()
    }

