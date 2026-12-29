    #[test]
    fn x86_64_sysv_layouts_compute_padding_offsets_enum_payloads_and_builtin_containers() {
        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Aligned".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field("flag", LayoutType::Bool),
                        field("count", LayoutType::I64),
                        field("text", LayoutType::String),
                        field(
                            "token",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
            FrontendTypeLayout {
                name: "Payload".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Enum {
                    variants: vec![
                        LayoutVariant {
                            name: "Empty".into(),
                            fields: vec![],
                        },
                        LayoutVariant {
                            name: "Text".into(),
                            fields: vec![field("text", LayoutType::String)],
                        },
                        LayoutVariant {
                            name: "Pair".into(),
                            fields: vec![
                                field("id", LayoutType::I64),
                                field(
                                    "token",
                                    LayoutType::Named {
                                        name: "probe.Token".into(),
                                        args: vec![],
                                    },
                                ),
                            ],
                        },
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).unwrap();
        let target = TargetDataLayout::x86_64_sysv();

        let aligned = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "Aligned".into(),
                args: vec![],
            },
            &target,
        )
        .unwrap();
        assert_eq!((aligned.size, aligned.align), (48, 8));
        let ComputedLayoutKind::Struct { fields } = aligned.kind else {
            panic!("Aligned debe materializarse como struct");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| (field.name.as_str(), field.offset))
                .collect::<Vec<_>>(),
            vec![("flag", 0), ("count", 8), ("text", 16), ("token", 40)],
        );

        let payload = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "Payload".into(),
                args: vec![],
            },
            &target,
        )
        .unwrap();
        assert_eq!((payload.size, payload.align), (32, 8));
        let ComputedLayoutKind::Enum {
            tag_offset,
            payload_offset,
            variants,
        } = payload.kind
        else {
            panic!("Payload debe materializarse como enum");
        };
        assert_eq!(tag_offset, 0);
        assert_eq!(payload_offset, Some(8));
        let pair = variants
            .iter()
            .find(|variant| variant.name == "Pair")
            .unwrap();
        assert_eq!(
            pair.fields
                .iter()
                .map(|field| (field.name.as_str(), field.offset))
                .collect::<Vec<_>>(),
            vec![("id", 0), ("token", 8)],
        );

        for (ty, expected_size, expected_align) in [
            (LayoutType::String, 24, 8),
            (
                LayoutType::Named {
                    name: "Option".into(),
                    args: vec![LayoutType::String],
                },
                32,
                8,
            ),
            (
                LayoutType::Named {
                    name: "Result".into(),
                    args: vec![LayoutType::I64, LayoutType::String],
                },
                32,
                8,
            ),
            (
                LayoutType::Named {
                    name: "List".into(),
                    args: vec![LayoutType::String],
                },
                32,
                8,
            ),
            (
                LayoutType::Named {
                    name: "Map".into(),
                    args: vec![LayoutType::String, LayoutType::I64],
                },
                48,
                8,
            ),
            (
                LayoutType::Named {
                    name: "probe.Token".into(),
                    args: vec![],
                },
                8,
                8,
            ),
        ] {
            let computed = compute_type_layout(&verified, &ty, &target).unwrap();
            assert_eq!(
                (computed.size, computed.align),
                (expected_size, expected_align),
                "{ty:?}"
            );
        }
    }

    #[test]
    fn aarch64_linux_lp64_profile_computes_verified_storage_layouts() {
        let verified =
            verify_type_layouts(&layouts_fixture()).expect("layouts de prueba verificables");
        let target = TargetDataLayout::aarch64_linux_aapcs64();
        target.verify().expect("perfil AAPCS64 válido");

        assert_eq!(
            (
                target.pointer_size,
                target.pointer_align,
                target.usize_size,
                target.usize_align,
                target.bool_size,
                target.bool_align,
                target.enum_tag_size,
                target.enum_tag_align,
                target.file_descriptor_size,
                target.file_descriptor_align,
            ),
            (8, 8, 8, 8, 1, 1, 4, 4, 4, 4),
        );

        let envelope = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "Envelope".into(),
                args: Vec::new(),
            },
            &target,
        )
        .expect("layout AArch64 de Envelope");
        assert_eq!((envelope.size, envelope.align), (48, 8));

        let string = compute_type_layout(&verified, &LayoutType::String, &target)
            .expect("layout AArch64 de String");
        assert_eq!((string.size, string.align), (24, 8));

        let list = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "List".into(),
                args: vec![LayoutType::String],
            },
            &target,
        )
        .expect("layout AArch64 de List[String]");
        assert_eq!((list.size, list.align), (32, 8));
    }

