    #[test]
    fn verified_cfg_move_installs_the_value_in_its_new_owner_and_drops_it_there() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction, OwnershipOperation,
            OwnershipTerminator, PlacePath, Projection,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendExpression, FrontendExpressionKind, FrontendLocal, Type,
            ValueId,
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
        let token_root = LayoutType::Named {
            name: "probe.Token".into(),
            args: vec![],
        };
        let pair_plan = DropGluePlan::build(&verified, pair_root).unwrap().unwrap();
        let token_plan = DropGluePlan::build(&verified, token_root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([
            (token_root, token_plan),
            (
                LayoutType::Named {
                    name: "Pair".into(),
                    args: vec![],
                },
                pair_plan,
            ),
        ]);

        let source = PlacePath {
            local: LocalId(1),
            projections: vec![Projection::Field("left".into())],
        };
        let destination = PlacePath::root(LocalId(2));
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: vec![
                        OwnershipInstruction::Event(OwnershipEvent::Move {
                            place: source.clone(),
                        }),
                        OwnershipInstruction::Event(OwnershipEvent::Init {
                            place: destination.clone(),
                        }),
                        OwnershipInstruction::Operation(OwnershipOperation::Declare {
                            local: LocalId(2),
                            value: ValueId(2),
                        }),
                    ],
                    terminator: OwnershipTerminator::Jump(1),
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![
                        OwnershipInstruction::Event(OwnershipEvent::Drop {
                            place: PlacePath::root(LocalId(1)),
                            ty: Type::Resource("Pair".into()),
                        }),
                        OwnershipInstruction::Event(OwnershipEvent::Drop {
                            place: destination.clone(),
                            ty: Type::Resource("probe.Token".into()),
                        }),
                    ],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };

        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.locals.push(FrontendLocal {
            id: LocalId(2),
            name: "new_owner".into(),
            ty: Type::Resource("probe.Token".into()),
            mutable: false,
            parameter: None,
        });
        function.expressions.extend([
            FrontendExpression {
                id: ValueId(1),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
            FrontendExpression {
                id: ValueId(2),
                ty: Type::Resource("probe.Token".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Field {
                    base: ValueId(1),
                    name: "left".into(),
                },
            },
        ]);

        let mut slots = BTreeMap::from([
            (
                LocalId(1),
                Some(pair_value(
                    Some(DropValue::External(11)),
                    Some(DropValue::External(22)),
                )),
            ),
            (LocalId(2), None),
        ]);
        let mut runtime = counting_runtime();

        let result =
            execute_verified_drop_path(&function, &[0, 1], &mut slots, &plans, &mut runtime)
                .expect("la transferencia al nuevo titular y sus dos Drop son válidos");

        assert_eq!(result.exit, DropPathExit::Return);
        assert!(
            result.transfers.is_empty(),
            "el valor ya no queda fuera del CFG"
        );
        assert_eq!(result.installed_transfers.len(), 1);
        assert_eq!(result.installed_transfers[0].source, source);
        assert_eq!(result.installed_transfers[0].destination, destination);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(
            runtime.order,
            vec![22, 11],
            "Pair destruye el campo restante y el nuevo titular destruye el campo transferido"
        );
        assert!(slots[&LocalId(1)].is_none());
        assert!(slots[&LocalId(2)].is_none());
    }

