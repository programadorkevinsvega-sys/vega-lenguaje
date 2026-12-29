    #[test]
    fn verified_cfg_drop_skips_a_partially_moved_field_and_drops_the_rest_once() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction, OwnershipTerminator,
        };
        use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, Type};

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
        let verified = verify_type_layouts(&layouts).unwrap();
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let token_root = LayoutType::Named {
            name: "probe.Token".into(),
            args: vec![],
        };
        let token_plan = DropGluePlan::build(&verified, token_root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan), (token_root.clone(), token_plan)]);
        let place = crate::ownership_cfg::PlacePath {
            local: LocalId(1),
            projections: vec![crate::ownership_cfg::Projection::Field("left".into())],
        };
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                        place: place.clone(),
                    })],
                    terminator: OwnershipTerminator::Jump(1),
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: crate::ownership_cfg::PlacePath::root(LocalId(1)),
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

        let result =
            execute_verified_drop_path(&function, &[0, 1], &mut slots, &plans, &mut runtime)
                .expect("Move parcial y Drop recursivo");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(
            result.transfers.len(),
            1,
            "el campo movido debe pasar al nuevo dueño"
        );
        assert_eq!(result.transfers[0].source, place);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 1);
        assert_eq!(
            runtime.order,
            vec![22],
            "la limpieza de Pair solo destruye el campo restante"
        );

        let transferred = result.transfers.into_iter().next().unwrap();
        execute_drop_glue(&plans[&token_root], transferred.value, &mut runtime)
            .expect("el nuevo titular destruye el valor movido");
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(
            runtime.order,
            vec![22, 11],
            "cada titular ejecuta su destructor una vez"
        );
        assert!(slots[&LocalId(1)].is_none());
    }

