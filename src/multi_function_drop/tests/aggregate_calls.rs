    #[test]
    fn own_aggregate_call_return_preserves_nested_owner_identities() {
        let pair_layout = FrontendTypeLayout {
            name: "Pair".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![
                    crate::verified_ir::LayoutField {
                        name: "left".into(),
                        ty: LayoutType::Named {
                            name: "Token".into(),
                            args: Vec::new(),
                        },
                    },
                    crate::verified_ir::LayoutField {
                        name: "right".into(),
                        ty: LayoutType::Named {
                            name: "Token".into(),
                            args: Vec::new(),
                        },
                    },
                ],
            },
        };
        let verified = verify_type_layouts(&[token_layout(), pair_layout.clone()])
            .expect("Pair[Token] layouts verificables");
        let pair_type = LayoutType::Named {
            name: "Pair".into(),
            args: Vec::new(),
        };
        let pair_glue = DropGluePlan::build(&verified, pair_type.clone())
            .expect("plan recursivo de Pair")
            .expect("Pair contiene dos recursos");
        let plans = BTreeMap::from([(pair_type, pair_glue)]);

        let relay = function(
            "relay_pair",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Pair".into()),
            vec![local(
                0,
                "pair",
                Type::Resource("Pair".into()),
                Some(ParamMode::Own),
            )],
            vec![FrontendExpression {
                id: ValueId(0),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            }],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(0))),
            }],
            Vec::new(),
        );
        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Pair".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("relay_pair".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Pair".into())],
                receiver_mode: None,
            },
        };
        let entry = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local(
                    0,
                    "source",
                    Type::Resource("Pair".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "destination", Type::Resource("Pair".into()), None),
                local(2, "call_result", Type::Resource("Pair".into()), None),
            ],
            vec![
                FrontendExpression {
                    id: ValueId(0),
                    ty: Type::Resource("Pair".into()),
                    access: FrontendAccess::Own,
                    kind: FrontendExpressionKind::Local(LocalId(0)),
                },
                call,
            ],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Declare {
                    local: LocalId(1),
                    value: ValueId(1),
                },
            }],
            vec![(ValueId(1), LocalId(2))],
        );

        let functions = lower_all(vec![entry, relay]);
        let module = FrontendModule {
            functions,
            declarations: Vec::new(),
            layouts: vec![token_layout(), pair_layout],
            borrow_contracts: Vec::new(),
            external_calls: Vec::new(),
            external_generics: Vec::new(),
            from_conversions: Vec::new(),
            monomorphized_instances: Vec::new(),
        };
        let paths = selected_paths(&module.functions);
        let mut runtime = CountingRuntime::default();
        let value = DropValue::Struct(BTreeMap::from([
            ("left".into(), Some(Box::new(DropValue::External(211)))),
            ("right".into(), Some(Box::new(DropValue::External(212)))),
        ]));

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(value))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("el agregado y sus campos deben conservar identidad en el retorno");

        assert_eq!(runtime.dropped, vec![211, 212]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        let root_owner = trace.argument_owners[0].1;
        assert_eq!(root_owner, DropOwnerId(0));
        assert_eq!(trace.argument_child_owners.len(), 1);
        assert_eq!(trace.argument_child_owners[0].0, 0);
        let argument_children = &trace.argument_child_owners[0].1;
        assert_eq!(argument_children.len(), 2);
        assert_eq!(
            argument_children[0].0,
            vec![Projection::Field("left".into())],
        );
        assert_eq!(
            argument_children[1].0,
            vec![Projection::Field("right".into())],
        );
        assert_eq!(trace.returned_owner, Some(root_owner));
        assert_eq!(trace.returned_child_owners, *argument_children);
        assert_eq!(
            result.destroyed_owners,
            vec![root_owner, argument_children[0].1, argument_children[1].1],
        );
        assert_eq!(result.max_call_depth, 2);
    }

    #[test]
    fn own_method_receiver_moves_into_self_and_is_dropped_by_the_callee() {
        let method = function(
            "Token::consume",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "self",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );

        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Method {
                    receiver: ValueId(0),
                    name: "consume".into(),
                },
                arguments: Vec::new(),
                argument_modes: Vec::new(),
                expected_argument_types: Vec::new(),
                receiver_mode: Some(ParamMode::Own),
            },
        };
        let entry = function(
            "entry",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0), call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(1)),
            }],
            Vec::new(),
        );

        let functions = lower_all(vec![entry, method]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(111)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("el receptor own self debe transferirse al método");

        assert_eq!(runtime.dropped, vec![111]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        assert_eq!(trace.callee, "Token::consume");
        assert!(trace.argument_owners.is_empty());
        let owner = trace
            .receiver_owner
            .expect("el receptor conserva identidad");
        assert_eq!(result.destroyed_owners, vec![owner]);
    }

