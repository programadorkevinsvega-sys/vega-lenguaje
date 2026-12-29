    #[test]
    fn el_ejemplo_de_la_api_no_da_errores() {
        let e = tipos(include_str!("../../ejemplos/api.lang"));
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn return_con_tipo_incorrecto() {
        let e = tipos("fn f() -> Int:\n    return \"hola\"\n");
        assert!(contiene(&e, "valor de `return`"), "{:?}", e);
    }

    #[test]
    fn falta_devolver_un_valor() {
        let e = tipos("fn f() -> Int:\n    x = 1\n");
        assert!(contiene(&e, "debe devolver `Int`"), "{:?}", e);
    }

    #[test]
    fn la_ultima_expresion_es_el_valor() {
        let e = tipos("fn f() -> Int:\n    1 + 2\n");
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn aridad_y_tipos_de_argumentos() {
        let src = "fn suma(a: Int, b: Int) -> Int:\n    return a + b\n\nfn f():\n    suma(1)\n    suma(1, \"x\")\n";
        let e = tipos(src);
        assert!(
            contiene(&e, "espera 2 argumento(s), pero recibió 1"),
            "{:?}",
            e
        );
        assert!(contiene(&e, "argumento 2 de `suma`"), "{:?}", e);
    }

    #[test]
    fn nombre_no_definido() {
        let e = tipos("fn f():\n    x = y\n");
        assert!(contiene(&e, "nombre no definido: `y`"), "{:?}", e);
    }

    #[test]
    fn interrogacion_exige_funcion_con_result() {
        let src = "fn g() -> Result[Int, Error]:\n    return Ok(1)\n\nfn f():\n    x = g()?\n";
        let e = tipos(src);
        assert!(
            contiene(&e, "solo se puede usar en funciones que devuelven Result"),
            "{:?}",
            e
        );
    }

    #[test]
    fn interrogacion_convierte_errores_con_from() {
        let base = "enum DbError:\n    Falla\n\nenum ApiError:\n    Db(DbError)\n\nfn a() -> Result[Int, DbError]:\n    return Ok(1)\n\nfn b() -> Result[Int, ApiError]:\n    x = a()?\n    return Ok(x)\n";
        let mal = tipos(base);
        assert!(
            contiene(&mal, "falta `impl From[DbError] for ApiError`"),
            "{:?}",
            mal
        );
        let con_from = format!(
            "{}\nimpl From[DbError] for ApiError:\n    fn from(e: DbError) -> ApiError:\n        return ApiError.Db(e)\n",
            base
        );
        let bien = tipos(&con_from);
        assert!(bien.is_empty(), "{:?}", bien);
    }

    #[test]
    fn from_incompatible_se_rechaza_antes_de_codegen() {
        let source = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nimpl From[Source] for Destination:\n    fn from(value: Int) -> Destination:\n        return Destination(\"wrong source\")\n";
        let errors = tipos(source);
        assert!(
            contiene(&errors, "requiere `fn from"),
            "una firma From con origen incompatible debe rechazarse: {:?}",
            errors
        );

        let wrong_destination = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nstruct Other:\n    value: String\n\nimpl From[Source] for Destination:\n    fn from(value: Source) -> Other:\n        return Other(\"wrong destination\")\n";
        let errors = tipos(wrong_destination);
        assert!(
            contiene(&errors, "requiere `fn from"),
            "una firma From con destino incompatible debe rechazarse: {:?}",
            errors
        );

        let missing_method = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nimpl From[Source] for Destination:\n    fn other(value: Source) -> Destination:\n        return Destination(\"missing from\")\n";
        let errors = tipos(missing_method);
        assert!(
            contiene(&errors, "requiere un único `fn from` no genérico"),
            "una impl From sin el método from debe rechazarse: {:?}",
            errors
        );

        let generic_method = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nimpl From[Source] for Destination:\n    fn from[T](value: Source) -> Destination:\n        return Destination(\"generic from unsupported\")\n";
        let errors = tipos(generic_method);
        assert!(
            contiene(&errors, "requiere un único `fn from` no genérico"),
            "un método From genérico debe rechazarse mientras impls genéricas no estén soportadas: {:?}",
            errors
        );
    }
