    #[test]
    fn execute_drop_glue_releases_real_list_storage_and_each_dynamic_id() {
        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "List".into(),
            args: vec![LayoutType::String],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let allocation = |id| RuntimeAllocation {
            id: AllocationId(id),
            bytes: 64,
            align: 8,
        };
        let value = DropValue::ListBuffer {
            storage: allocation(100),
            elements: vec![
                DynamicDropElement {
                    id: DynamicElementId(1),
                    value: DropValue::StringBuffer {
                        allocation: allocation(101),
                        len: 5,
                    },
                },
                DynamicDropElement {
                    id: DynamicElementId(2),
                    value: DropValue::StringBuffer {
                        allocation: allocation(102),
                        len: 7,
                    },
                },
            ],
        };
        let mut runtime = PhysicalRuntime::default();
        execute_drop_glue(&plan, value, &mut runtime).expect("Drop físico");
        assert_eq!(
            runtime.events,
            vec![
                "retire:1",
                "free:101",
                "retire:2",
                "free:102",
                "free:100",
                "container:List:2",
            ]
        );
    }

    #[test]
    fn verified_cfg_join_drops_a_nested_owner_exactly_once_on_both_branch_paths() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction, OwnershipTerminator,
        };
        use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, Type, ValueId};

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

        // Una rama destruye el recurso antes de la unión; la otra lo deja
        // vivo. El Drop común debe actuar solo en la rama que aún lo posee.
        let place = crate::ownership_cfg::PlacePath::root(LocalId(1));
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 1,
                        else_block: 2,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: place.clone(),
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Jump(3),
                },
                OwnershipBlock {
                    id: 2,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(3),
                },
                OwnershipBlock {
                    id: 3,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place,
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);

        for path in [&[0, 1, 3][..], &[0, 2, 3][..]] {
            let mut slots = BTreeMap::from([(
                LocalId(1),
                Some(pair_value(
                    Some(DropValue::External(11)),
                    Some(DropValue::External(22)),
                )),
            )]);
            let mut runtime = counting_runtime();

            let exit =
                execute_verified_drop_path(&function, path, &mut slots, &plans, &mut runtime)
                    .expect("ruta CFG y Drop glue válidos");

            assert_eq!(exit.exit, DropPathExit::Return);
            assert!(exit.transfers.is_empty());
            assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
            assert_eq!(runtime.order, vec![11, 22]);
            assert!(
                slots[&LocalId(1)].is_none(),
                "el slot debe quedar consumido"
            );
        }
    }

