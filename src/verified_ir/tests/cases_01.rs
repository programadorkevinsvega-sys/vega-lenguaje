    #[test]
    fn verifies_frontend_drop_layouts_with_the_explicit_aarch64_profile() {
        let mut frontend_function = FrontendFunction {
            name: "consume_text".into(),
            params: vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![FrontendLocal {
                id: LocalId(0),
                name: "text".into(),
                ty: Type::String,
                mutable: true,
                parameter: Some(ParamMode::Own),
            }],
            expressions: Vec::new(),
            temporary_values: Vec::new(),
            body: Vec::new(),
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        };
        let signatures = vec![frontend_function.clone()];
        frontend_function.ownership_cfg =
            crate::ownership_cfg::lower_function(&frontend_function, &signatures, &[])
                .expect("CFG de ownership de la función");

        let module = Module {
            functions: Vec::new(),
            frontend: Some(FrontendModule {
                functions: vec![frontend_function],
                declarations: Vec::new(),
                layouts: Vec::new(),
                borrow_contracts: Vec::new(),
                external_calls: Vec::new(),
                external_generics: Vec::new(),
                from_conversions: Vec::new(),
                monomorphized_instances: Vec::new(),
            }),
            resource_ssa: None,
            resource_low_level: None,
        };
        assert!(verify_with_target(
            &module,
            &crate::drop_glue::TargetDataLayout::aarch64_linux_aapcs64(),
        )
        .is_ok());
    }

    #[test]
    fn accepts_typed_scalar_return() {
        let function = function(
            "main",
            vec![],
            Type::I64,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    def(0, Type::I64),
                    InstructionKind::Const {
                        value: Constant::I64(42),
                    },
                )],
                Terminator::Return(Some(ValueId(0))),
            )],
        );
        assert!(verified(function).is_ok());
    }

    #[test]
    fn rejects_result_type_forgery() {
        let function = function(
            "main",
            vec![],
            Type::Bool,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    def(0, Type::Bool),
                    InstructionKind::Const {
                        value: Constant::I64(42),
                    },
                )],
                Terminator::Return(Some(ValueId(0))),
            )],
        );
        assert!(has_error(verified(function), "tipo declarado"));
    }

    #[test]
    fn rejects_non_dominating_value() {
        let function = function(
            "main",
            vec![],
            Type::I64,
            vec![],
            vec![
                block(
                    0,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![instruction(
                        def(1, Type::I64),
                        InstructionKind::Const {
                            value: Constant::I64(1),
                        },
                    )],
                    Terminator::Jump(BlockId(3)),
                ),
                block(2, vec![], Terminator::Jump(BlockId(3))),
                block(3, vec![], Terminator::Return(Some(ValueId(1)))),
            ],
        );
        assert!(has_error(verified(function), "no está definido"));
    }

    #[test]
    fn requires_owned_parameters_to_be_destroyed() {
        let resource = Type::String;
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", resource, true)],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        assert!(has_error(verified(function), "sin MoveOut o Drop"));
    }

    #[test]
    fn accepts_move_store_and_exactly_one_drop() {
        let resource = Type::String;
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", resource.clone(), true),
                local("destination", resource, true),
            ],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::String),
                        InstructionKind::MoveOut { local: LocalId(0) },
                    ),
                    instruction(
                        None,
                        InstructionKind::Store {
                            local: LocalId(1),
                            value: ValueId(0),
                        },
                    ),
                    instruction(None, InstructionKind::Drop { local: LocalId(1) }),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(verified(function).is_ok());
    }

    #[test]
    fn rejects_double_drop() {
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(None, InstructionKind::Drop { local: LocalId(0) }),
                    instruction(None, InstructionKind::Drop { local: LocalId(0) }),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "sin un recurso inicializado"));
    }

