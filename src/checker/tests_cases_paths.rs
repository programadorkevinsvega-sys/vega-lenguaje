#[test]
fn rutas_de_lugares_respetan_campos_y_prefijos() {
    let root = PlacePath {
        root: "p".into(),
        projections: vec![],
    };
    let a = PlacePath {
        root: "p".into(),
        projections: vec![Projection::Field("a".into())],
    };
    let b = PlacePath {
        root: "p".into(),
        projections: vec![Projection::Field("b".into())],
    };
    assert!(places_overlap(&root, &a));
    assert!(places_overlap(&a, &root));
    assert!(!places_overlap(&a, &b));
}

#[test]
fn indices_desconocidos_se_consideran_potencialmente_aliasados() {
    let a = PlacePath {
        root: "xs".into(),
        projections: vec![Projection::IndexUnknown],
    };
    let b = a.clone();
    assert!(places_overlap(&a, &b));
    let campo = PlacePath {
        root: "xs".into(),
        projections: vec![Projection::Field("items".into())],
    };
    assert!(!places_overlap(&a, &campo));
}

#[test]
fn varios_prestamos_de_lectura_en_una_llamada_son_validos() {
    let src = "fn leer(a: Buffer, b: Buffer):\n    return\n\nfn f():\n    x = Buffer(1)\n    leer(x, x)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn campos_disjuntos_admiten_prestamos_mutables_simultaneos() {
    let src = "struct Par:\n    a: Buffer\n    b: Buffer\n\nfn intercambiar(a: mut Buffer, b: mut Buffer):\n    return\n\nfn f():\n    var p = Par(Buffer(1), Buffer(2))\n    intercambiar(mut p.a, mut p.b)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn raiz_y_campo_no_admiten_prestamos_mutables_simultaneos() {
    let src = "struct Caja:\n    valor: Buffer\n\nfn usar(a: mut Caja, b: Buffer):\n    return\n\nfn f():\n    var c = Caja(Buffer(1))\n    usar(mut c, c.valor)\n";
    let e = errores(src);
    assert!(contiene(&e, "varias veces"), "{:?}", e);
}

#[test]
fn uso_despues_de_mover() {
    let e = errores("fn f():\n    a = Buffer(8)\n    b = a\n    print(a)\n");
    assert!(
        contiene(&e, "`a` se usa después de haberse movido"),
        "{:?}",
        e
    );
}

#[test]
fn usar_varias_veces_sin_mover_es_valido() {
    let e = errores("fn f():\n    a = Buffer(8)\n    print(a)\n    print(a)\n");
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn mut_y_lectura_en_la_misma_llamada() {
    let e = errores("fn g(a: mut Buffer, b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    g(mut x, x)\n");
    assert!(contiene(&e, "varias veces"), "{:?}", e);
}

#[test]
fn campos_distintos_no_se_consideran_alias_mutable() {
    let src = "struct Par:\n    a: Buffer\n    b: Buffer\n\nfn crear(p: Par) -> Par:\n    return Par(p.a, p.b)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn el_mismo_campo_sigue_siendo_alias_mutable() {
    let src = "struct Par:\n    a: Buffer\n\nfn usar(a: mut Buffer, b: Buffer):\n    return\n\nfn f():\n    var p = Par(Buffer(1))\n    usar(mut p.a, p.a)\n";
    let e = errores(src);
    assert!(contiene(&e, "varias veces"), "{:?}", e);
}

#[test]
fn tal_vez_movido_tras_if() {
    let src = format!(
        "{}fn f(c: Bool):\n    x = Buffer(1)\n    if c:\n        consumir(x)\n    print(x)\n",
        CONSUMIR
    );
    let e = errores(&src);
    assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
}

#[test]
fn rama_que_termina_en_return_no_cuenta() {
    let src = format!(
            "{}fn f(c: Bool):\n    x = Buffer(1)\n    if c:\n        consumir(x)\n        return\n    print(x)\n",
            CONSUMIR
        );
    let e = errores(&src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn mover_dentro_de_un_bucle() {
    let src = format!(
        "{}fn f():\n    x = Buffer(1)\n    while true:\n        consumir(x)\n",
        CONSUMIR
    );
    let e = errores(&src);
    assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
}

#[test]
fn reasignar_variable_inmutable() {
    let e = errores("fn f():\n    x = 1\n    x = 2\n");
    assert!(contiene(&e, "no es mutable"), "{:?}", e);
    let ok = errores("fn f():\n    var y = 1\n    y = 2\n");
    assert!(ok.is_empty(), "{:?}", ok);
}

#[test]
fn no_se_mueve_un_prestamo() {
    let e = errores("fn g(b: Buffer):\n    c = b\n    return\n");
    assert!(contiene(&e, "préstamo"), "{:?}", e);
    let ok = errores("fn g(n: Int):\n    c = n\n    d = n\n    return\n");
    assert!(ok.is_empty(), "{:?}", ok);
}

#[test]
fn mut_requiere_variable_mutable() {
    let pre = "fn llenar(b: mut Buffer):\n    return\n\n";
    let e = errores(&format!(
        "{}fn f():\n    x = Buffer(1)\n    llenar(mut x)\n",
        pre
    ));
    assert!(contiene(&e, "no es mutable"), "{:?}", e);
    let ok = errores(&format!(
        "{}fn f():\n    var x = Buffer(1)\n    llenar(mut x)\n",
        pre
    ));
    assert!(ok.is_empty(), "{:?}", ok);
}

#[test]
fn mut_sobrante_en_la_llamada() {
    let src =
        "fn leer(b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    leer(mut x)\n";
    let e = errores(src);
    assert!(contiene(&e, "el parámetro no es `mut`"), "{:?}", e);
}

#[test]
fn lista_congelada_durante_el_for() {
    let e = errores(
        "fn f():\n    var lista: List[Int] = []\n    for x in lista:\n        lista.push(x)\n",
    );
    assert!(contiene(&e, "congelada"), "{:?}", e);
}

#[test]
fn modificar_campo_de_self_exige_mut_self() {
    let mal =
        errores("impl User:\n    fn renombrar(self, n: own String):\n        self.name = n\n");
    assert!(contiene(&mal, "no puedes modificar `self`"), "{:?}", mal);
    let bien =
        errores("impl User:\n    fn renombrar(mut self, n: own String):\n        self.name = n\n");
    assert!(bien.is_empty(), "{:?}", bien);
}

#[test]
fn metodo_own_self_mueve_el_receptor() {
    let src = "struct Cuenta:\n    id: Int\n\nimpl Cuenta:\n    fn cerrar(own self):\n        return\n\nfn f():\n    c = Cuenta(1)\n    c.cerrar()\n    c.cerrar()\n";
    let e = errores(src);
    assert!(
        contiene(&e, "`c` se usa después de haberse movido"),
        "{:?}",
        e
    );
}
use super::support::{contiene, errores, CONSUMIR};
use super::{PlacePath, Projection};
use crate::checker::places_overlap;
