    #[test]
    fn verified_drop_path_follows_nested_loop_continue_and_break_edges() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{Type, ValueId};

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
        let owner = PlacePath::root(LocalId(1));

        // 3 -> 4 -> 2 is continue del bucle interior; 2 -> 5 es break
        // interior; 6 -> 0 es continue exterior; 0 -> 7 sale del bucle exterior.
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 1,
                        else_block: 7,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(2),
                },
                OwnershipBlock {
                    id: 2,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 3,
                        else_block: 5,
                    },
                },
                OwnershipBlock {
                    id: 3,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(4),
                },
                OwnershipBlock {
                    id: 4,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(2),
                },
                OwnershipBlock {
                    id: 5,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(6),
                },
                OwnershipBlock {
                    id: 6,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(0),
                },
                OwnershipBlock {
                    id: 7,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: owner,
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);
        let mut slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();

        let result = execute_verified_drop_path(
            &function,
            &[0, 1, 2, 3, 4, 2, 5, 6, 0, 7],
            &mut slots,
            &plans,
            &mut runtime,
        )
        .expect("la ruta debe seguir exclusivamente aristas del CFG anidado");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.order, vec![11, 22]);
        assert!(slots[&LocalId(1)].is_none());
    }

    #[test]
    fn verified_drop_path_cleans_before_explicit_unreachable_termination() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::Type;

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
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: PlacePath::root(LocalId(1)),
                    ty: Type::Resource("Pair".into()),
                })],
                terminator: OwnershipTerminator::Unreachable,
            }],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);
        let mut slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();

        let result = execute_verified_drop_path(&function, &[0], &mut slots, &plans, &mut runtime)
            .expect("Unreachable no puede omitir la limpieza explícita");

        assert_eq!(result.exit, DropPathExit::Unreachable);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert!(slots[&LocalId(1)].is_none());
    }

