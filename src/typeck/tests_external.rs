    #[test]
    fn contratos_externos_tipan_funciones_metodos_y_campos() {
        let src = "import store\n\nextern store:\n    type Handle\n    type Row:\n        value: String\n    fn connect(url: String) -> store.Handle\n    fn read(self: mut store.Handle, key: String) -> Result[store.Row, Error]\n\nfn use_store(handle: mut store.Handle) -> Result[String, Error]:\n    row = handle.read(\"name\")?\n    return Ok(row.value)\n";
        let errors = tipos(src);
        assert!(errors.is_empty(), "{:?}", errors);
    }

    #[test]
    fn typeck_rechaza_read_de_registro_externo_con_string() {
        let errors = tipos("import store\n\nextern store:\n    type Row:\n        name: String\n    fn inspect(value: store.Row) -> Int\n");
        assert!(
            contiene(&errors, "vista ABI no propietaria recursiva"),
            "{:?}",
            errors
        );
    }

    #[test]
    fn typeck_rechaza_mut_string_en_contrato_externo() {
        let errors =
            tipos("import store\n\nextern store:\n    fn mutate(value: mut String) -> Unit\n");
        assert!(
            contiene(&errors, "vista ABI no propietaria recursiva"),
            "{:?}",
            errors
        );
    }

    #[test]
    fn contratos_rust_admiten_string_str_result_y_from() {
        let src = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    type OtherFailure
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
    fn consume(text: own String) -> Int
    fn checked(text: read String) -> Result[Int, rust_math.Failure]
    fn fail() -> Result[Unit, rust_math.Failure]

fn main() -> Result[Unit, rust_math.OtherFailure]:
    var text = "Vega"
    view = rust_math.prefix(text)
    print(view)
    rust_math.append(mut text)
    length = rust_math.consume(text)
    checked = rust_math.checked("input")?
    rust_math.fail()?
    print(length + checked)
    return Ok(unit)
"#;
        let errors = tipos(src);
        assert!(errors.is_empty(), "{:?}", errors);
    }

    #[test]
    fn rechaza_from_rust_que_no_es_un_prestamo_read_del_origen() {
        let missing = tipos(
            "import rust_math\nextern \"Rust\" rust_math:\n    fn prefix(text: read String) -> str\n"
        );
        assert!(
            contiene(&missing, "debe declarar su origen"),
            "{:?}",
            missing
        );

        let moved_origin = tipos(
            "import rust_math\nextern \"Rust\" rust_math:\n    fn prefix(text: own String) -> str from text\n"
        );
        assert!(contiene(&moved_origin, "origen"), "{:?}", moved_origin);
    }

    #[test]
    fn result_rust_difiere_from_se_verifica_en_rustc_y_no_por_supocision() {
        let accepted = tipos(
            r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    type OtherFailure
    fn fail() -> Result[Unit, rust_math.Failure]
fn main() -> Result[Unit, rust_math.OtherFailure]:
    rust_math.fail()?
    return Ok(unit)
"#,
        );
        assert!(accepted.is_empty(), "{:?}", accepted);
    }

    #[test]
    fn tipo_cualificado_sin_declaracion_externa_es_error() {
        let src = "import store\n\nfn bad(handle: store.Handle):\n    return\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let errors = check_types(&program);
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("sin declaración verificable")),
            "{:?}",
            errors
        );
    }
