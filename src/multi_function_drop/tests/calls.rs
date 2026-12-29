    #[test]
    fn own_call_runs_callee_and_drops_transferred_owner_once() {
        let callee = function(
            "consume",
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
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );

        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("consume".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let caller = function(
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

        let functions = lower_all(vec![caller, callee]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(77)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("ejecución inter-función own");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.dropped, vec![77]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        assert_eq!(trace.caller, "entry");
        assert_eq!(trace.callee, "consume");
        assert_eq!(trace.argument_owners.len(), 1);
        assert_eq!(trace.argument_owners[0].0, 0);
        assert_eq!(trace.returned_owner, None);
        assert_eq!(result.destroyed_owners, vec![trace.argument_owners[0].1]);
    }

    #[test]
    fn returned_owner_keeps_identity_across_frames_and_drops_in_caller() {
        let callee = function(
            "relay",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Token".into()),
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0)],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(0))),
            }],
            Vec::new(),
        );

        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("relay".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let caller = function(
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
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "destination", Type::Resource("Token".into()), None),
                local(2, "call_result", Type::Resource("Token".into()), None),
            ],
            vec![local_owner_expression(0, 0), call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Declare {
                    local: LocalId(1),
                    value: ValueId(1),
                },
            }],
            vec![(ValueId(1), LocalId(2))],
        );

        let functions = lower_all(vec![caller, callee]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(88)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("retorno y transferencia automática");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.dropped, vec![88]);
        assert_eq!(result.calls.len(), 1);
        let trace = &result.calls[0];
        let argument_owner = trace.argument_owners[0].1;
        assert_eq!(trace.returned_owner, Some(argument_owner));
        assert_eq!(result.destroyed_owners, vec![argument_owner]);
        assert!(result.returned.is_none());
        assert_eq!(result.max_call_depth, 2);
    }

    #[test]
    fn chained_call_result_can_be_returned_through_an_intermediate_frame() {
        let identity = function(
            "identity",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Token".into()),
            vec![local(
                0,
                "token",
                Type::Resource("Token".into()),
                Some(ParamMode::Own),
            )],
            vec![local_owner_expression(0, 0)],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(0))),
            }],
            Vec::new(),
        );

        let identity_call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("identity".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
                receiver_mode: None,
            },
        };
        let relay = function(
            "relay",
            vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Resource("Token".into()),
            vec![
                local(
                    0,
                    "token",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "identity_result", Type::Resource("Token".into()), None),
            ],
            vec![local_owner_expression(0, 0), identity_call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(1))),
            }],
            vec![(ValueId(1), LocalId(1))],
        );

        let relay_call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("relay".into()),
                arguments: vec![ValueId(0)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![Type::Resource("Token".into())],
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
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(1, "destination", Type::Resource("Token".into()), None),
                local(2, "relay_result", Type::Resource("Token".into()), None),
            ],
            vec![local_owner_expression(0, 0), relay_call],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Declare {
                    local: LocalId(1),
                    value: ValueId(1),
                },
            }],
            vec![(ValueId(1), LocalId(2))],
        );

        let functions = lower_all(vec![entry, relay, identity]);
        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(109)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("la identidad debe sobrevivir a dos llamadas y dos retornos");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(result.max_call_depth, 3);
        assert_eq!(runtime.dropped, vec![109]);
        assert_eq!(result.calls.len(), 2);

        let owner = result.calls[0].argument_owners[0].1;
        assert_eq!(result.calls[1].argument_owners[0].1, owner);
        assert_eq!(result.calls[1].returned_owner, Some(owner));
        assert_eq!(result.calls[0].returned_owner, Some(owner));
        assert_eq!(result.destroyed_owners, vec![owner]);
        assert!(result.returned.is_none());
    }

