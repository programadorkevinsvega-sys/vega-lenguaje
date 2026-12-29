    #[test]
    fn verified_drop_path_drops_owners_on_return_and_question_propagation() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendExpression, FrontendExpressionKind, Type, ValueId,
            ValueOwnership,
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
        let pair_root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let pair_plan = DropGluePlan::build(&verified, pair_root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(pair_root, pair_plan)]);
        let owner = PlacePath::root(LocalId(1));
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Try {
                        operand: ValueId(1),
                        result: ValueId(2),
                        error_conversion: None,
                        success: 1,
                        error: 2,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: owner.clone(),
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
                OwnershipBlock {
                    id: 2,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: owner,
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Propagate {
                        operand: ValueId(1),
                        result: ValueId(2),
                        error_conversion: None,
                    },
                },
            ],
        };
        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.expressions.push(FrontendExpression {
            id: ValueId(1),
            ty: Type::Vega {
                head: "Result".into(),
                args: vec![Type::I64, Type::Resource("ProbeError".into())],
                ownership: ValueOwnership::Owned,
            },
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Symbol("result".into()),
        });
        function.expressions.push(FrontendExpression {
            id: ValueId(2),
            ty: Type::I64,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Try(ValueId(1)),
        });

        for (path, expected_exit) in [
            (&[0, 1][..], DropPathExit::Return),
            (&[0, 2][..], DropPathExit::Propagate),
        ] {
            let mut slots = BTreeMap::from([(
                LocalId(1),
                Some(pair_value(
                    Some(DropValue::External(11)),
                    Some(DropValue::External(22)),
                )),
            )]);
            let mut runtime = counting_runtime();
            let result =
                execute_verified_drop_path(&function, path, &mut slots, &plans, &mut runtime)
                    .expect("el camino de Return/? debe limpiar el propietario");

            assert_eq!(result.exit, expected_exit);
            assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
            assert_eq!(runtime.order, vec![11, 22]);
            assert!(slots[&LocalId(1)].is_none());
        }
    }

