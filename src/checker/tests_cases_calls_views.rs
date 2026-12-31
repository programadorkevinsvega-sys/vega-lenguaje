#[test]
fn los_errores_llevan_la_linea() {
    let e = completos("fn f():\n    a = Buffer(8)\n    b = a\n    print(a)\n");
    assert_eq!(e.len(), 1, "{:?}", e);
    assert_eq!(e[0].line, 4);
    assert!(e[0].to_string().contains("línea 4"), "{}", e[0]);
}

#[test]
fn copy_se_deduce_de_los_tipos_inferidos() {
    let src = "fn g() -> Option[Int]:\n    return None\n\nfn f():\n    a = g()\n    b = a\n    c = a\n    print(b)\n    print(c)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn metodos_con_el_mismo_nombre_en_tipos_distintos() {
    let src = "struct A:\n    x: Int\n\nstruct B:\n    x: Int\n\nimpl A:\n    fn cerrar(own self):\n        return\n\nimpl B:\n    fn cerrar(self):\n        return\n\nfn f():\n    a = A(1)\n    a.cerrar()\n    a.cerrar()\n    b = B(1)\n    b.cerrar()\n    b.cerrar()\n";
    let e = errores(src);
    assert!(
        contiene(&e, "`a` se usa después de haberse movido"),
        "{:?}",
        e
    );
    assert!(!contiene(&e, "`b`"), "{:?}", e);
}

#[test]
fn elemento_de_un_for_no_se_puede_mover() {
    let src = "struct Buf:\n    n: Int\n\nfn consumir(b: own Buf):\n    return\n\nfn f(items: List[Buf]):\n    for it in items:\n        consumir(it)\n";
    let e = errores(src);
    assert!(contiene(&e, "préstamo"), "{:?}", e);
}

#[test]
fn push_mueve_el_argumento_a_la_lista() {
    let src = "fn f():\n    var xs: List[String] = []\n    s = \"a\" + \"b\"\n    xs.push(s)\n    print(s)\n";
    let e = errores(src);
    assert!(
        contiene(&e, "`s` se usa después de haberse movido"),
        "{:?}",
        e
    );
}

#[test]
fn vista_from_congela_origen_hasta_ultimo_uso() {
    let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    texto.push(\"!\")\n    print(v)\n";
    let e = errores(src);
    assert!(contiene(&e, "préstamo compartido"), "{:?}", e);
}

#[test]
fn vista_from_permite_mutar_origen_despues_del_ultimo_uso() {
    let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    print(v)\n    texto.push(\"!\")\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn las_vistas_asignadas_en_ramas_conservan_todos_los_origenes_posibles() {
    let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f(c: Bool):\n    var a = \"a\"\n    var b = \"b\"\n    var v = vista(a)\n    if c:\n        v = vista(b)\n    a.push(\"!\")\n    b.push(\"!\")\n    print(v)\n";
    let e = errores(src);
    assert!(contiene(&e, "préstamo compartido"), "{:?}", e);
    assert!(e.iter().any(|m| m.contains("`a`")), "{:?}", e);
    assert!(e.iter().any(|m| m.contains("`b`")), "{:?}", e);
}

#[test]
fn llamada_indirecta_con_alias_a_funcion_conserva_su_firma() {
    let src =
        "fn leer(x: Buffer):\n    return\n\nfn f():\n    x = Buffer(1)\n    g = leer\n    g(x)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn llamada_indirecta_con_firma_detecta_alias_mutable() {
    let src = "fn usar(a: mut Buffer, b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    g = usar\n    g(mut x, x)\n";
    let e = errores(src);
    assert!(contiene(&e, "varias veces"), "{:?}", e);
}

#[test]
fn llamada_indirecta_sin_firma_de_ownership_se_rechaza() {
    let src = "fn f(g: Fn):\n    g()\n";
    let e = errores(src);
    assert!(contiene(&e, "llamada indirecta"), "{:?}", e);
}

#[test]
fn contrato_externo_verifica_tipos_y_mueve_argumento_own() {
    let src = "import db\n\nstruct Caja:\n    valor: Int\n\nfn f(conn: db.Conn, caja: own Caja):\n    conn.consume(caja)\n    print(caja.valor)\n";
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    let contracts =
        ContractRegistry::parse("method db.Conn.consume(Caja) -> Unit ; self=read ; modes=own")
            .expect("contrato");
    let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
    assert!(type_errors.is_empty(), "{:?}", type_errors);
    let errors = check_program_with(&program, facts);
    assert!(
        errors
            .iter()
            .any(|e| e.msg.contains("se usa después de haberse movido")),
        "{:?}",
        errors
    );
}

#[test]
fn contrato_externo_de_vista_congela_receptor_hasta_ultimo_uso() {
    let src = "import db\n\nfn f(req: mut db.Request):\n    v = req.param(\"id\")\n    req.touch()\n    print(v)\n";
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    let contracts = ContractRegistry::parse(
            "method db.Request.param(String) -> str ; self=read ; modes=read ; from=self\nmethod db.Request.touch() -> Unit ; self=mut ; modes=",
        ).expect("contratos");
    let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
    assert!(type_errors.is_empty(), "{:?}", type_errors);
    let errors = check_program_with(&program, facts);
    assert!(
        errors.iter().any(|e| e.msg.contains("préstamo compartido")),
        "{:?}",
        errors
    );
}

#[test]
fn contrato_externo_de_vista_libera_receptor_despues_del_ultimo_uso() {
    let src = "import db\n\nfn f(req: mut db.Request):\n    v = req.param(\"id\")\n    print(v)\n    req.touch()\n";
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    let contracts = ContractRegistry::parse(
            "method db.Request.param(String) -> str ; self=read ; modes=read ; from=self\nmethod db.Request.touch() -> Unit ; self=mut ; modes=",
        ).expect("contratos");
    let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
    assert!(type_errors.is_empty(), "{:?}", type_errors);
    let errors = check_program_with(&program, facts);
    assert!(errors.is_empty(), "{:?}", errors);
}
use super::support::{completos, contiene, errores};
use super::{check_program_with, ContractRegistry, Lexer, Parser};
