    #[test]
    fn verified_drop_path_rejects_an_edge_not_present_in_the_cfg() {
        use crate::ownership_cfg::{OwnershipBlock, OwnershipCfg, OwnershipTerminator};
        use crate::verified_ir::Type;

        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(1),
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![crate::ownership_cfg::OwnershipInstruction::Event(
                        crate::ownership_cfg::OwnershipEvent::Drop {
                            place: crate::ownership_cfg::PlacePath::root(LocalId(1)),
                            ty: Type::Resource("Pair".into()),
                        },
                    )],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);
        let error = execute_verified_drop_path(
            &function,
            &[0, 0, 1],
            &mut BTreeMap::new(),
            &BTreeMap::new(),
            &mut counting_runtime(),
        )
        .expect_err("el harness no debe inventar una arista");
        assert!(error.contains("arista"));
    }

    #[test]
    fn nested_struct_and_active_enum_variant_drop_each_owner_once_in_declaration_order() {
        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts válidos");
        let root = LayoutType::Named {
            name: "Envelope".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root)
            .expect("plan")
            .expect("enum propietario");
        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        let value = DropValue::Enum {
            variant: "Data".into(),
            fields: vec![
                Some(Box::new(struct_value(vec![
                    ("token", DropValue::External(11)),
                    ("text", DropValue::String("owned".into())),
                ]))),
                Some(Box::new(DropValue::External(22))),
            ],
        };
        execute_drop_glue(&plan, value, &mut runtime).expect("drop recursivo");
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.strings_dropped.load(Ordering::SeqCst), 1);
        assert_eq!(runtime.order, vec![11, 22]);
    }

    #[test]
    fn enum_drop_touches_only_the_active_variant_and_moved_fields_are_skipped() {
        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts válidos");
        let root = LayoutType::Named {
            name: "Envelope".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        execute_drop_glue(
            &plan,
            DropValue::Enum {
                variant: "Failed".into(),
                fields: vec![Some(Box::new(DropValue::External(99)))],
            },
            &mut runtime,
        )
        .unwrap();
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 1);
        assert_eq!(runtime.order, vec![99]);

        let mut moved_runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        execute_drop_glue(
            &plan,
            DropValue::Enum {
                variant: "Data".into(),
                fields: vec![
                    Some(Box::new(DropValue::Struct(BTreeMap::from([
                        ("token".into(), None),
                        ("text".into(), None),
                    ])))),
                    None,
                ],
            },
            &mut moved_runtime,
        )
        .unwrap();
        assert_eq!(moved_runtime.external_drops.load(Ordering::SeqCst), 0);
        assert_eq!(moved_runtime.strings_dropped.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn generic_layouts_are_instantiated_and_list_indirection_allows_recursive_nodes() {
        let layouts = vec![FrontendTypeLayout {
            name: "Node".into(),
            generic_params: vec![LayoutGenericParameter {
                name: "T".into(),
                bounds: vec![],
            }],
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![
                    field("value", LayoutType::Parameter("T".into())),
                    field(
                        "children",
                        LayoutType::Named {
                            name: "List".into(),
                            args: vec![LayoutType::Named {
                                name: "Node".into(),
                                args: vec![LayoutType::Parameter("T".into())],
                            }],
                        },
                    ),
                ],
            },
        }];
        let verified = verify_type_layouts(&layouts).expect("List corta recursión inline");
        let root = LayoutType::Named {
            name: "Node".into(),
            args: vec![LayoutType::String],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        assert!(plan
            .functions
            .keys()
            .any(|ty| matches!(ty, LayoutType::Named { name, .. } if name == "List")));
    }

    #[test]
    fn by_value_recursion_is_rejected_but_heap_indirection_is_accepted() {
        let recursive = vec![FrontendTypeLayout {
            name: "Cycle".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field(
                    "next",
                    LayoutType::Named {
                        name: "Cycle".into(),
                        args: vec![],
                    },
                )],
            },
        }];
        let errors = verify_type_layouts(&recursive).expect_err("recursión inline infinita");
        assert!(errors
            .iter()
            .any(|error| error.contains("recursión por valor")));

        let indirect = vec![FrontendTypeLayout {
            name: "Link".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field(
                    "children",
                    LayoutType::Named {
                        name: "List".into(),
                        args: vec![LayoutType::Named {
                            name: "Link".into(),
                            args: vec![],
                        }],
                    },
                )],
            },
        }];
        verify_type_layouts(&indirect).expect("List es indirección de heap");
    }

