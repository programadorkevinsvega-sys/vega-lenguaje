use super::*;
use crate::lexer::Lexer;

fn parse(src: &str) -> Program {
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    Parser::new(tokens).parse_program().expect("parser")
}

fn falla(src: &str) -> bool {
    match Lexer::new(src).tokenize() {
        Ok(tokens) => Parser::new(tokens).parse_program().is_err(),
        Err(_) => true,
    }
}

fn first_fn(src: &str) -> FnDecl {
    match parse(src).items.into_iter().next() {
        Some(Item::Fn(f)) => f,
        other => panic!("se esperaba una función, llegó {:?}", other),
    }
}

fn int(v: i64) -> Expr {
    Expr::Lit(Literal::Int(v))
}

#[test]
fn ejemplo_api_completo() {
    let p = parse(include_str!("../../ejemplos/api.lang"));
    // 2 imports + 2 contratos extern + 1 struct + 3 funciones
    assert_eq!(p.items.len(), 8);
    assert!(matches!(p.items[4], Item::Struct(_)));
}

#[test]
fn modos_de_parametros() {
    let f = first_fn("fn f(a: Int, b: mut Buffer, c: own Buffer, d: str):\n    return\n");
    let modes: Vec<Mode> = f.params.iter().map(|p| p.mode).collect();
    assert_eq!(modes, vec![Mode::Read, Mode::Mut, Mode::Own, Mode::Read]);
}

#[test]
fn self_con_modos() {
    let src = "impl User:\n    fn a(self):\n        return\n    fn b(mut self, n: String):\n        return\n    fn c(own self):\n        return\n";
    match parse(src).items.into_iter().next() {
        Some(Item::Impl(i)) => {
            let modes: Vec<Mode> = i.fns.iter().map(|f| f.params[0].mode).collect();
            assert_eq!(modes, vec![Mode::Read, Mode::Mut, Mode::Own]);
            assert_eq!(i.fns[0].params[0].name, "self");
            assert_eq!(i.fns[1].params.len(), 2);
        }
        other => panic!("se esperaba un impl, llegó {:?}", other),
    }
}

#[test]
fn declaraciones_y_asignaciones() {
    let f = first_fn("fn f():\n    x = 1\n    var y = 2\n    y = 3\n    z: Int = 4\n");
    let b = f.body.unwrap();
    assert!(matches!(&b[0].kind, StmtKind::Assign { .. }));
    assert!(matches!(&b[1].kind, StmtKind::Let { mutable: true, .. }));
    assert!(matches!(&b[2].kind, StmtKind::Assign { .. }));
    assert!(matches!(&b[3].kind, StmtKind::Let { mutable: false, .. }));
}

#[test]
fn precedencia_de_operadores() {
    let f = first_fn("fn f():\n    x = 1 + 2 * 3\n");
    let b = f.body.unwrap();
    let esperado = binary(BinOp::Add, int(1), binary(BinOp::Mul, int(2), int(3)));
    match &b[0].kind {
        StmtKind::Assign { value, .. } => assert_eq!(value, &esperado),
        otro => panic!("se esperaba una asignación, llegó {:?}", otro),
    }
}

#[test]
fn if_elif_else() {
    let src = "fn f():\n    if a:\n        return 1\n    elif b:\n        return 2\n    else:\n        return 3\n";
    let b = first_fn(src).body.unwrap();
    match &b[0].kind {
        StmtKind::If {
            branches,
            else_body,
        } => {
            assert_eq!(branches.len(), 2);
            assert!(else_body.is_some());
        }
        otro => panic!("se esperaba un if, llegó {:?}", otro),
    }
}

#[test]
fn match_con_brazo_de_bloque() {
    let src = "fn f():\n    match x:\n        Ok(v) -> v\n        Err(e) ->\n            log(e)\n            return\n        _ -> 0\n";
    let b = first_fn(src).body.unwrap();
    match &b[0].kind {
        StmtKind::Match { arms, .. } => {
            assert_eq!(arms.len(), 3);
            assert_eq!(arms[1].body.len(), 2);
            assert_eq!(arms[2].pattern, Pattern::Wildcard);
        }
        otro => panic!("se esperaba un match, llegó {:?}", otro),
    }
}

#[test]
fn from_self_se_acepta_como_origen_contextual() {
    let source = "import rust_math\nextern \"Rust\" rust_math:\n    type TextSource\n    fn view(self: read rust_math.TextSource) -> str from self\n";
    let program = parse(source);
    let Some(Item::Extern(external)) = program.items.last() else {
        panic!("se esperaba extern Rust");
    };
    assert_eq!(external.functions[0].from.as_deref(), Some("self"));
}

#[test]
fn from_contextual_y_atributo_de_variante() {
    let src = "@derive(Error)\nenum E:\n    @from Db(DbError)\n    NoEncontrado\n\nfn primera(a: str, b: str) -> str from a:\n    return a\n";
    let p = parse(src);
    match &p.items[0] {
        Item::Enum(e) => {
            assert_eq!(e.attrs[0].name, "derive");
            assert_eq!(e.variants[0].attrs[0].name, "from");
            assert_eq!(e.variants[0].fields.len(), 1);
            assert!(e.variants[1].fields.is_empty());
        }
        otro => panic!("se esperaba un enum, llegó {:?}", otro),
    }
    match &p.items[1] {
        Item::Fn(f) => assert_eq!(f.from.as_deref(), Some("a")),
        otro => panic!("se esperaba una función, llegó {:?}", otro),
    }
}

#[test]
fn impl_de_trait_con_generics() {
    let src = "impl From[DbError] for ApiError:\n    fn from(e: DbError) -> ApiError:\n        return e\n";
    match parse(src).items.into_iter().next() {
        Some(Item::Impl(i)) => {
            assert_eq!(i.target.name, "From");
            assert_eq!(i.target.args.len(), 1);
            assert_eq!(i.for_type.unwrap().name, "ApiError");
            assert_eq!(i.fns[0].name, "from");
        }
        other => panic!("se esperaba un impl, llegó {:?}", other),
    }
}

#[test]
fn generics_con_limites() {
    let f = first_fn("fn p[T: Describible + Clone](items: List[T]):\n    return\n");
    assert_eq!(f.generics.len(), 1);
    assert_eq!(f.generics[0].bounds.len(), 2);
}

#[test]
fn trait_con_firma_y_cuerpo_por_defecto() {
    let src = "trait Describible:\n    fn describir(self) -> String\n    fn corto(self) -> String:\n        return \"x\"\n";
    match parse(src).items.into_iter().next() {
        Some(Item::Trait(t)) => {
            assert!(t.fns[0].body.is_none());
            assert!(t.fns[1].body.is_some());
        }
        other => panic!("se esperaba un trait, llegó {:?}", other),
    }
}

#[test]
fn llamada_con_mut_y_try_y_await() {
    let f = first_fn("async fn f():\n    await g(mut x, 1)?\n");
    let b = f.body.unwrap();
    assert!(f.is_async);
    match &b[0].kind {
        StmtKind::Expr(Expr::Await(inner)) => match inner.as_ref() {
            Expr::Try(call) => match call.as_ref() {
                Expr::Call { args, .. } => {
                    assert!(args[0].mutable);
                    assert!(!args[1].mutable);
                }
                otro => panic!("se esperaba una llamada, llegó {:?}", otro),
            },
            otro => panic!("se esperaba '?', llegó {:?}", otro),
        },
        otro => panic!("se esperaba await, llegó {:?}", otro),
    }
}

#[test]
fn las_sentencias_guardan_su_linea() {
    let b = first_fn("fn f():\n    x = 1\n\n    y = 2\n").body.unwrap();
    assert_eq!(b[0].line, 2);
    assert_eq!(b[1].line, 4);
}

#[test]
fn parsea_contratos_externos_con_tipos_y_receptores() {
    let src = "import db\n\nextern db:\n    type Conn\n    type Row:\n        name: String\n    fn connect(url: String) -> db.Conn\n    fn query(self: mut db.Conn, sql: String) -> db.Row\n";
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("extern parse");
    assert!(
        matches!(program.items.last(), Some(Item::Extern(ex)) if ex.module == "db" && ex.types.len() == 2 && ex.functions.len() == 2)
    );
}

#[test]
fn modo_read_explicito_en_parametros_externos() {
    let src = "import mathkit\n\nextern \"Rust\" mathkit:\n    type Counter\n    fn inspect(value: read mathkit.Counter) -> Int\n    fn value(self: read mathkit.Counter) -> Int\n";
    let program = Parser::new(Lexer::new(src).tokenize().expect("lexer"))
        .parse_program()
        .expect("extern read parse");
    let Some(Item::Extern(external)) = program.items.last() else {
        panic!("se esperaba extern Rust");
    };
    assert_eq!(external.functions[0].params[0].mode, Mode::Read);
    assert_eq!(external.functions[1].params[0].mode, Mode::Read);
}

#[test]
fn parsea_abi_rust_explicito_y_mantiene_c_legacy() {
    let rust =
        parse("import mathkit\n\nextern \"Rust\" mathkit:\n    fn add(a: Int, b: Int) -> Int\n");
    assert!(matches!(
        rust.items.last(),
        Some(Item::Extern(ex)) if ex.abi == ExternAbi::Rust && ex.module == "mathkit"
    ));

    let c = parse("import mathkit\n\nextern mathkit:\n    fn add(a: Int, b: Int) -> Int\n");
    assert!(matches!(
        c.items.last(),
        Some(Item::Extern(ex)) if ex.abi == ExternAbi::C && ex.module == "mathkit"
    ));

    let explicit_c =
        parse("import mathkit\n\nextern \"C\" mathkit:\n    fn add(a: Int, b: Int) -> Int\n");
    assert!(matches!(
        explicit_c.items.last(),
        Some(Item::Extern(ex)) if ex.abi == ExternAbi::C && ex.module == "mathkit"
    ));
}

#[test]
fn rechaza_abis_externos_desconocidos() {
    assert!(falla(
        "import mathkit\n\nextern \"C++\" mathkit:\n    fn add(a: Int) -> Int\n"
    ));
    assert!(falla(
        "import mathkit\n\nextern \"Rust2024\" mathkit:\n    fn add(a: Int) -> Int\n"
    ));
}

#[test]
fn errores_de_sintaxis() {
    assert!(falla("fn f():\n    1 + = 2\n"));
    assert!(falla("fn f(:\n    return\n"));
    assert!(falla("x = 1\n"));
    assert!(falla("fn f():\n    f() = 3\n"));
    assert!(falla("fn f()\n    return\n"));
}
