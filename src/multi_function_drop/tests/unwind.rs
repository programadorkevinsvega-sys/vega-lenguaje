    #[test]
    fn panic_unwind_drops_live_owners_in_caller_frames_inner_to_outer() {
        let explode = function(
            "explode",
            Vec::new(),
            Type::Unit,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let call = FrontendExpression {
            id: ValueId(1),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("explode".into()),
                arguments: Vec::new(),
                argument_modes: Vec::new(),
                expected_argument_types: Vec::new(),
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

        let mut functions = lower_all(vec![entry, explode]);
        let panicking = functions
            .iter_mut()
            .find(|function| function.name == "explode")
            .expect("función panic");
        panicking.ownership_cfg.blocks[0].terminator =
            crate::ownership_cfg::OwnershipTerminator::Unreachable;

        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([(LocalId(0), Some(DropValue::External(301)))]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("panic debe limpiar el frame caller");

        assert_eq!(result.exit, DropPathExit::Unreachable);
        assert_eq!(runtime.dropped, vec![301]);
        assert_eq!(result.unwound_frames, vec!["explode", "entry"]);
        assert_eq!(result.destroyed_owners.len(), 1);
        assert!(result.returned.is_none());
    }

    #[test]
    fn panic_unwind_destroys_pending_own_arguments_before_live_locals() {
        let explode = function(
            "explode",
            Vec::new(),
            Type::Resource("Token".into()),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let outer = function(
            "outer",
            vec![
                FrontendParameter {
                    local: LocalId(0),
                    mode: ParamMode::Own,
                },
                FrontendParameter {
                    local: LocalId(1),
                    mode: ParamMode::Own,
                },
            ],
            Type::Unit,
            vec![
                local(
                    0,
                    "first",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(
                    1,
                    "second",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
            ],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let explode_call = FrontendExpression {
            id: ValueId(2),
            ty: Type::Resource("Token".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("explode".into()),
                arguments: Vec::new(),
                argument_modes: Vec::new(),
                expected_argument_types: Vec::new(),
                receiver_mode: None,
            },
        };
        let outer_call = FrontendExpression {
            id: ValueId(3),
            ty: Type::Unit,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("outer".into()),
                arguments: vec![ValueId(0), ValueId(2)],
                argument_modes: vec![ParamMode::Own, ParamMode::Own],
                expected_argument_types: vec![
                    Type::Resource("Token".into()),
                    Type::Resource("Token".into()),
                ],
                receiver_mode: None,
            },
        };
        let entry = function(
            "entry",
            vec![
                FrontendParameter {
                    local: LocalId(0),
                    mode: ParamMode::Own,
                },
                FrontendParameter {
                    local: LocalId(1),
                    mode: ParamMode::Own,
                },
            ],
            Type::Unit,
            vec![
                local(
                    0,
                    "first",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(
                    1,
                    "second",
                    Type::Resource("Token".into()),
                    Some(ParamMode::Own),
                ),
                local(2, "$tmp_explode", Type::Resource("Token".into()), None),
            ],
            vec![
                local_owner_expression(0, 0),
                local_owner_expression(1, 1),
                explode_call,
                outer_call,
            ],
            vec![FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(3)),
            }],
            vec![(ValueId(2), LocalId(2))],
        );

        let mut functions = lower_all(vec![entry, outer, explode]);
        let panicking = functions
            .iter_mut()
            .find(|function| function.name == "explode")
            .expect("función panic");
        panicking.ownership_cfg.blocks[0].terminator =
            crate::ownership_cfg::OwnershipTerminator::Unreachable;

        let module = module(functions);
        let paths = selected_paths(&module.functions);
        let (token_type, token_glue) = token_plan();
        let plans = BTreeMap::from([(token_type, token_glue)]);
        let mut runtime = CountingRuntime::default();

        let result = execute_verified_drop_program_path(
            &module,
            "entry",
            BTreeMap::from([
                (LocalId(0), Some(DropValue::External(401))),
                (LocalId(1), Some(DropValue::External(402))),
            ]),
            &paths,
            &plans,
            &mut runtime,
        )
        .expect("unwind debe destruir pending own y locales vivos");

        assert_eq!(result.exit, DropPathExit::Unreachable);
        assert_eq!(runtime.dropped, vec![402, 401]);
        assert_eq!(result.unwound_frames, vec!["explode", "entry"]);
        assert_eq!(result.destroyed_owners.len(), 2);
    }

