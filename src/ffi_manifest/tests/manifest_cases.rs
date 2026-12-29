    fn c_manifest() -> FfiManifest {
        let mut manifest = FfiManifest {
            schema_version: MANIFEST_SCHEMA_VERSION,
            library: LibraryIdentity {
                name: "mathkit".into(),
                module: Some("mathkit".into()),
                version: "1.4.0".into(),
                kind: LibraryKind::Static,
                artifact: Some("libmathkit.a".into()),
            },
            abi: AbiDescriptor {
                language: AbiLanguage::C,
                profile: "vega-c".into(),
                version: Some(SUPPORTED_C_ABI_VERSION),
            },
            target: TargetDescriptor {
                triple: "x86_64-unknown-linux-gnu".into(),
            },
            toolchain: ToolchainDescriptor {
                compiler: "gcc".into(),
                version: "13.2.0".into(),
                host: "x86_64-unknown-linux-gnu".into(),
                options: vec!["-O2".into()],
            },
            interface: InterfaceDescriptor {
                symbols: vec![SymbolDescriptor {
                    name: "mathkit_add".into(),
                    kind: SymbolKind::Function,
                    receiver: None,
                    parameters: vec![
                        ParameterDescriptor {
                            name: "a".into(),
                            ty: "Int".into(),
                            mode: ParameterMode::Read,
                        },
                        ParameterDescriptor {
                            name: "b".into(),
                            ty: "Int".into(),
                            mode: ParameterMode::Read,
                        },
                    ],
                    return_type: Some("Int".into()),
                    return_ownership: ReturnOwnership::Trivial,
                }],
                types: vec![],
            },
            link: LinkDescriptor {
                libraries: vec!["mathkit".into()],
                search_paths: vec!["/opt/lib".into()],
                arguments: vec!["-lm".into()],
            },
            fingerprint: String::new(),
        };
        manifest.refresh_fingerprint().unwrap();
        manifest
    }

    #[test]
    fn acepta_manifest_c_v2_y_verifica_contexto() {
        let manifest = c_manifest();
        assert!(manifest.validate().is_ok());
        assert!(manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                compiler: "gcc",
                compiler_version: "13.2.0",
                profile: "vega-c",
                abi_version: Some(2),
                host: "x86_64-unknown-linux-gnu",
                options: &["-O2".into()],
            })
            .is_ok());
    }

    #[test]
    fn rechaza_abi_c_no_soportado() {
        let mut manifest = c_manifest();
        manifest.abi.version = Some(1);
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest
            .validate()
            .unwrap_err()
            .contains("ABI C incompatible"));
    }

    #[test]
    fn rechaza_fingerprint_modificado() {
        let mut manifest = c_manifest();
        manifest.library.version = "1.4.1".into();
        assert!(manifest
            .validate()
            .unwrap_err()
            .contains("fingerprint FFI no coincide"));
    }

    #[test]
    fn rechaza_esquema_desconocido_y_campos_no_reconocidos() {
        let manifest = c_manifest();
        let mut value: serde_json::Value =
            serde_json::from_str(&manifest.to_json_pretty().unwrap()).unwrap();
        value["schema_version"] = serde_json::json!(99);
        let parsed = FfiManifest::parse_and_validate(&value.to_string()).unwrap_err();
        assert!(parsed.contains("esquema FFI no soportada"));

        value["schema_version"] = serde_json::json!(1);
        value["surprise"] = serde_json::json!(true);
        assert!(FfiManifest::parse_and_validate(&value.to_string())
            .unwrap_err()
            .contains("unknown field"));
    }

    #[test]
    fn rechaza_campos_abi_incompatibles() {
        let mut manifest = c_manifest();
        manifest.target.triple = "aarch64-unknown-linux-gnu".into();
        manifest.refresh_fingerprint().unwrap();
        let error = manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                host: "x86_64-unknown-linux-gnu",
                compiler: "gcc",
                compiler_version: "13.2.0",
                profile: "vega-c",
                abi_version: Some(2),
                options: &["-O2".into()],
            })
            .unwrap_err();
        assert!(error.contains("target"));
    }

    #[test]
    fn requiere_destructor_para_recurso_opaco_propietario() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "Connection".into(),
            representation: TypeRepresentation::Opaque,
            ownership: ResourceOwnership::Owned,
            destructor: None,
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().unwrap_err().contains("destructor"));
    }

    #[test]
    fn destructor_debe_consumir_el_receptor() {
        let mut manifest = c_manifest();
        manifest.interface.symbols.push(SymbolDescriptor {
            name: "destroy".into(),
            kind: SymbolKind::Destructor,
            receiver: Some(ParameterDescriptor {
                name: "self".into(),
                ty: "Connection".into(),
                mode: ParameterMode::Read,
            }),
            parameters: vec![],
            return_type: None,
            return_ownership: ReturnOwnership::Trivial,
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().unwrap_err().contains("receiver own"));
    }

    #[test]
    fn fingerprint_se_sella_y_valida_en_roundtrip_json() {
        let mut draft = c_manifest();
        draft.fingerprint.clear();
        draft.refresh_fingerprint().unwrap();
        let json = serde_json::to_string_pretty(&draft).unwrap();
        let parsed = FfiManifest::parse_and_validate(&json).unwrap();
        assert_eq!(parsed.fingerprint.len(), 64);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn verifica_opciones_de_compilacion_y_host_exactos() {
        let manifest = c_manifest();
        let error = manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                host: "aarch64-unknown-linux-gnu",
                compiler: "gcc",
                compiler_version: "13.2.0",
                profile: "vega-c",
                abi_version: Some(2),
                options: &["-O3".into()],
            })
            .unwrap_err();
        assert!(error.contains("toolchain.host"));
        assert!(error.contains("toolchain.options"));
    }

    #[test]
    fn rechaza_vista_con_ownership_propietario() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "StringView".into(),
            representation: TypeRepresentation::View,
            ownership: ResourceOwnership::Owned,
            destructor: None,
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest
            .validate()
            .unwrap_err()
            .contains("ownership borrowed"));
    }

    #[test]
    fn parsea_y_rechaza_triple_invalido() {
        let mut manifest = c_manifest();
        manifest.target.triple = "linux".into();
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest
            .validate()
            .unwrap_err()
            .contains("target triple inválido"));
    }

    #[test]
    fn admite_metodos_records_y_bibliotecas_compartidas() {
        let mut manifest = c_manifest();
        manifest.library.kind = LibraryKind::Shared;
        manifest.interface.types.push(TypeDescriptor {
            name: "Counter".into(),
            representation: TypeRepresentation::Record,
            ownership: ResourceOwnership::Trivial,
            destructor: None,
            fields: vec![FieldDescriptor {
                name: "value".into(),
                ty: "Int".into(),
            }],
        });
        manifest.interface.symbols.push(SymbolDescriptor {
            name: "counter_update".into(),
            kind: SymbolKind::Method,
            receiver: Some(ParameterDescriptor {
                name: "self".into(),
                ty: "Counter".into(),
                mode: ParameterMode::Mut,
            }),
            parameters: vec![ParameterDescriptor {
                name: "replacement".into(),
                ty: "Counter".into(),
                mode: ParameterMode::Own,
            }],
            return_type: Some("Counter".into()),
            return_ownership: ReturnOwnership::Owned,
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().is_ok());
    }

    #[test]
    fn los_retornos_prestados_y_propietarios_exigen_tipo() {
        for ownership in [ReturnOwnership::Owned, ReturnOwnership::Borrowed] {
            let mut manifest = c_manifest();
            manifest.interface.symbols[0].return_type = None;
            manifest.interface.symbols[0].return_ownership = ownership;
            manifest.refresh_fingerprint().unwrap();
            assert!(manifest.validate().unwrap_err().contains("sin return_type"));
        }
    }

    #[test]
    fn admite_recurso_opaco_prestado_sin_destructor() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "BorrowedHandle".into(),
            representation: TypeRepresentation::Opaque,
            ownership: ResourceOwnership::Borrowed,
            destructor: None,
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().is_ok());
    }
