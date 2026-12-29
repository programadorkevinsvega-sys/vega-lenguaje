    #[test]
    fn verified_drop_path_returns_owner_to_caller_for_single_destruction() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendExpression, FrontendExpressionKind, Type, ValueId,
        };

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan)]);
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                    place: PlacePath::root(LocalId(1)),
                })],
                terminator: OwnershipTerminator::Return(Some(ValueId(1))),
            }],
        };
        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.return_type = Type::Resource("Pair".into());
        function.expressions.push(FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Pair".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Local(LocalId(1)),
        });

        let mut slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();
        let returned =
            execute_verified_drop_path(&function, &[0], &mut slots, &plans, &mut runtime)
                .expect("el propietario debe salir por Return como transferencia");

        assert_eq!(returned.exit, DropPathExit::Return);
        assert_eq!(returned.transfers.len(), 1);
        assert_eq!(
            returned.transfers[0].destination,
            Some(DropPathDestination::Return)
        );
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 0);
        assert!(slots[&LocalId(1)].is_none());

        let callee_cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: PlacePath::root(LocalId(1)),
                    ty: Type::Resource("Pair".into()),
                })],
                terminator: OwnershipTerminator::Return(None),
            }],
        };
        let callee = drop_path_function(Type::Resource("Pair".into()), callee_cfg);
        let transfer = returned.transfers.into_iter().next().unwrap();
        let mut callee_slots = BTreeMap::from([(LocalId(1), Some(transfer.value))]);
        let caller_result =
            execute_verified_drop_path(&callee, &[0], &mut callee_slots, &plans, &mut runtime)
                .expect("el caller destruye el valor retornado bajo su propia titularidad");

        assert_eq!(caller_result.exit, DropPathExit::Return);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.order, vec![11, 22]);
        assert!(callee_slots[&LocalId(1)].is_none());
    }

    #[test]
    fn verified_drop_path_hands_own_call_argument_to_callee_and_callee_drops_it() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendCallable, FrontendExpression, FrontendExpressionKind,
            ParamMode, Type, ValueId,
        };

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan)]);
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                    place: PlacePath::root(LocalId(1)),
                })],
                terminator: OwnershipTerminator::Return(Some(ValueId(2))),
            }],
        };
        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.return_type = Type::Resource("Pair".into());
        function.expressions.extend([
            FrontendExpression {
                id: ValueId(1),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
            FrontendExpression {
                id: ValueId(2),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Call {
                    callee: FrontendCallable::Named("consume".into()),
                    arguments: vec![ValueId(1)],
                    argument_modes: vec![ParamMode::Own],
                    expected_argument_types: vec![Type::Resource("Pair".into())],
                    receiver_mode: None,
                },
            },
        ]);

        let mut caller_slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();
        let call =
            execute_verified_drop_path(&function, &[0], &mut caller_slots, &plans, &mut runtime)
                .expect("la llamada debe identificar el parámetro own de destino");

        assert_eq!(call.transfers.len(), 1);
        assert_eq!(
            call.transfers[0].destination,
            Some(DropPathDestination::CallArgument {
                call: ValueId(2),
                index: 0,
            })
        );
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 0);
        assert!(caller_slots[&LocalId(1)].is_none());

        let callee_cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: PlacePath::root(LocalId(1)),
                    ty: Type::Resource("Pair".into()),
                })],
                terminator: OwnershipTerminator::Return(None),
            }],
        };
        let callee = drop_path_function(Type::Resource("Pair".into()), callee_cfg);
        let transfer = call.transfers.into_iter().next().unwrap();
        let mut callee_slots = BTreeMap::from([(LocalId(1), Some(transfer.value))]);
        let result =
            execute_verified_drop_path(&callee, &[0], &mut callee_slots, &plans, &mut runtime)
                .expect("la función receptora debe destruir el argumento own una sola vez");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.order, vec![11, 22]);
        assert!(callee_slots[&LocalId(1)].is_none());
    }

