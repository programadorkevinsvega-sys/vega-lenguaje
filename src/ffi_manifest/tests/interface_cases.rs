    #[test]
    fn manifiesto_c_rechaza_bloque_extern_rust() {
        let source =
            "import mathkit\n\nextern \"Rust\" mathkit:\n    fn add(a: Int, b: Int) -> Int\n";
        let tokens = crate::lexer::Lexer::new(source).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        let error = interface_from_program(&program, "mathkit").unwrap_err();
        assert!(error.contains("manifiesto C v2 no puede sellar"));
    }

    #[test]
    fn deriva_interfaz_c_directamente_del_ast() {
        let source = r#"
import mathkit

extern mathkit:
    type Counter
    type Point:
        x: Int
        label: String
    fn add(a: Int, b: Int) -> Int
    fn value(self: mathkit.Counter) -> Int
    fn set(self: mut mathkit.Counter, value: Int) -> Unit
    fn consume(self: own mathkit.Counter) -> Unit
    fn title(text: String) -> str from text
"#;
        // El ejemplo de este test no necesita una función de aplicación.
        let tokens = crate::lexer::Lexer::new(source).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        let interface = interface_from_program(&program, "mathkit").unwrap();
        assert!(interface
            .symbols
            .iter()
            .any(|symbol| symbol.name == "vega_mathkit_add"));
        assert!(interface
            .symbols
            .iter()
            .any(|symbol| symbol.name == "vega_mathkit_Counter_drop"));
        assert!(interface
            .types
            .iter()
            .any(|ty| { ty.name == "mathkit.Point" && ty.ownership == ResourceOwnership::Owned }));
    }

    #[test]
    fn rechaza_declaraciones_genericas_para_manifiestos_hasta_resolver_especializaciones() {
        let source = r#"
import mathkit

extern mathkit:
    fn convert[T](value: T) -> T
"#;
        let tokens = crate::lexer::Lexer::new(source).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        assert!(interface_from_program(&program, "mathkit")
            .unwrap_err()
            .contains("función genérica"));
    }

    #[test]
    fn verifica_contrato_de_interfaz_exactamente() {
        let manifest = c_manifest();
        let json = serde_json::to_string(&manifest.interface).unwrap();
        let expected_json: InterfaceDescriptor = serde_json::from_str(&json).unwrap();
        assert!(manifest.verify_interface(&expected_json).is_ok());

        let mut expected = manifest.interface.clone();
        expected.symbols[0].parameters[0].mode = ParameterMode::Own;
        assert!(manifest
            .verify_interface(&expected)
            .unwrap_err()
            .contains("firmas"));
    }

    #[test]
    fn rechaza_tipos_y_destructores_distintos_en_interfaz() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "Session".into(),
            representation: TypeRepresentation::Opaque,
            ownership: ResourceOwnership::Owned,
            destructor: Some("session_drop".into()),
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();

        let mut expected = manifest.interface.clone();
        expected.types[0].destructor = Some("other_drop".into());
        assert!(manifest
            .verify_interface(&expected)
            .unwrap_err()
            .contains("destructores"));
    }
