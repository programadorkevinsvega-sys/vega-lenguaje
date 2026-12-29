    #[test]
    fn rechaza_vistas_en_campos_de_struct_y_enum() {
        let src = "struct Caja:\n    texto: str\n\nenum Dato:\n    Vacio\n    Texto(str)\n";
        let errs = tipos(src);
        assert!(
            contiene(&errs, "no puede almacenar una vista"),
            "{:?}",
            errs
        );
        assert!(contiene(&errs, "no puede almacenar vistas"), "{:?}", errs);
    }

    #[test]
    fn rechaza_vistas_anidadas_en_contenedores_propietarios() {
        let src =
            "struct Caja:\n    textos: List[str]\n\nfn f(xs: Option[Slice[Int]]):\n    return\n";
        let errs = tipos(src);
        assert!(contiene(&errs, "vista"), "{:?}", errs);
    }

    #[test]
    fn send_se_calcula_estructuralmente_para_tipos_propietarios() {
        let src = "struct Wrapper:\n    value: String\n\nfn exigir_send[T: Send](value: T):\n    return\n\nfn f(value: Wrapper, xs: List[String]):\n    exigir_send(value)\n    exigir_send(xs)\n";
        let errs = tipos(src);
        assert!(errs.is_empty(), "{:?}", errs);
    }

    #[test]
    fn tipos_externos_opacos_no_son_send_sin_contrato() {
        let src = "import db\n\nfn exigir_send[T: Send](value: T):\n    return\n\nfn f(conn: db.Conn):\n    exigir_send(conn)\n";
        let errs = tipos(src);
        assert!(contiene(&errs, "no implementa Send"), "{:?}", errs);
    }

    #[test]
    fn rechaza_parametros_y_retornos_de_vista_en_async() {
        let src = "async fn tarea(texto: str) -> str:\n    return texto\n";
        let errs = tipos(src);
        assert!(
            contiene(&errs, "async no puede recibir ni retornar vistas"),
            "{:?}",
            errs
        );
    }

    #[test]
    fn los_errores_llevan_la_linea() {
        let tokens = Lexer::new("fn f():\n    x = 1\n    y = z\n")
            .tokenize()
            .expect("lexer");
        let programa = Parser::new(tokens).parse_program().expect("parser");
        let errs = check_types(&programa);
        assert_eq!(errs.len(), 1, "{:?}", errs);
        assert_eq!(errs[0].line, 3);
        assert!(errs[0].to_string().contains("línea 3"), "{}", errs[0]);
    }

    #[test]
    fn los_hechos_clasifican_las_variables() {
        let src = "fn g() -> Option[Int]:\n    return None\n\nfn f(s: String, n: Int):\n    a = g()\n    b = s\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let programa = Parser::new(tokens).parse_program().expect("parser");
        let (errs, facts) = analyze(&programa);
        assert!(errs.is_empty(), "{:?}", errs);
        let k = |v: &str| facts.kinds[&("f".to_string(), v.to_string())];
        assert_eq!(k("n"), VarKind::Copy);
        assert_eq!(k("s"), VarKind::Owned);
        assert_eq!(k("a"), VarKind::Copy);
        assert_eq!(facts.heads[&("f".to_string(), "s".to_string())], "String");
    }

    #[test]
    fn string_y_str_son_tipos_distintos_y_no_se_convierten_implicitamente() {
        let owner_to_view = tipos(
            "fn needs_view(value: str):\n    return\n\nfn f(value: String):\n    needs_view(value)\n"
        );
        assert!(
            contiene(&owner_to_view, "se esperaba `str`, pero es `String`"),
            "{:?}",
            owner_to_view
        );

        let view_to_owner = tipos(
            "fn needs_owner(value: String):\n    return\n\nfn f(value: str):\n    needs_owner(value)\n"
        );
        assert!(
            contiene(&view_to_owner, "se esperaba `String`, pero es `str`"),
            "{:?}",
            view_to_owner
        );
    }
