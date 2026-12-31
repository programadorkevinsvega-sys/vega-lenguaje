#[test]
fn mover_un_campo_copy_no_mueve_el_campo() {
    let src = "struct Pair:\n    id: Int\n    name: String\n\nfn f(p: own Pair):\n    id = p.id\n    print(p.id)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn mover_un_campo_anidado_preserva_el_campo_hermano() {
    let src = "struct Buffer:\n    value: Int\n\nstruct Inner:\n    left: Buffer\n    right: Buffer\n\nstruct Outer:\n    inner: Inner\n    other: Buffer\n\nfn f(p: own Outer):\n    left = p.inner.left\n    print(p.inner.right.value)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn mover_un_campo_no_invalida_sus_hermanos() {
    let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    print(p.right.value)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn leer_un_campo_movido_se_rechaza() {
    let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    print(p.left.value)\n";
    let e = errores(src);
    assert!(contiene(&e, "campo p.left"), "{:?}", e);
}

#[test]
fn reinicializar_un_campo_movido_restablece_su_estado() {
    let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    p.left = Buffer(9)\n    print(p.left.value)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn consumir_un_campo_prestado_lo_clona_y_no_mueve_el_origen() {
    let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n\nfn f(p: Pair):\n    left = p.left\n    print(p.left.value)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn mover_un_campo_no_permite_mover_luego_la_raiz_completa() {
    let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    whole = p\n";
    let e = errores(src);
    assert!(contiene(&e, "campo p.left"), "{:?}", e);
}

#[test]
fn movimiento_parcial_en_una_rama_se_une_como_maybe_moved() {
    let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair, cond: Bool):\n    if cond:\n        left = p.left\n    print(p.left.value)\n";
    let e = errores(src);
    assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
}

#[test]
fn no_se_mueve_un_elemento_con_indice_dinamico_o_desconocido() {
    let src = "struct Buffer:\n    value: Int\n\nfn f(xs: own List[Buffer]):\n    x = xs[0]\n";
    let e = errores(src);
    assert!(contiene(&e, "índice desconocido"), "{:?}", e);
}

#[test]
fn una_vista_no_escapa_capturada_por_lambda() {
    let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    captura = |x| v\n";
    let e = errores(src);
    assert!(contiene(&e, "vista no puede escapar capturada"), "{:?}", e);
}

#[test]
fn una_vista_no_se_almacena_en_una_lista() {
    let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    xs = [vista(texto)]\n";
    let e = errores(src);
    assert!(contiene(&e, "no puede almacenarse en una List"), "{:?}", e);
}

#[test]
fn una_vista_viva_no_cruza_await() {
    let src = "fn vista(s: String) -> str from s:\n    return s\n\nasync fn pendiente() -> Int:\n    return 1\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    n = await pendiente()\n    print(v)\n";
    let e = errores(src);
    assert!(contiene(&e, "vista viva"), "{:?}", e);
}

#[test]
fn todas_las_rutas_de_un_alias_de_vista_deben_respetar_from() {
    let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f(cond: Bool, a: String, b: String) -> str from a:\n    var v = vista(a)\n    if cond:\n        v = vista(b)\n    return v\n";
    let e = errores(src);
    assert!(
        contiene(&e, "todas las rutas de la vista retornada"),
        "{:?}",
        e
    );
}

#[test]
fn api_con_declaraciones_extern_pasa_typeck_y_ownership() {
    let src = include_str!("../../ejemplos/api.lang");
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn llamada_a_funcion_externa_desconocida_se_rechaza() {
    let e = errores("fn f():\n    guardar_en_bd(1)\n");
    assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
}

#[test]
fn metodo_desconocido_no_se_infiere_por_su_nombre() {
    let src = "struct Caja:\n    valor: Int\n\nfn f(c: Caja):\n    c.clear()\n";
    let e = errores(src);
    assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
}

#[test]
fn metodo_de_otro_tipo_no_se_hereda_por_nombre() {
    let src = "struct A:\n    x: Int\n\nstruct B:\n    x: Int\n\nimpl A:\n    fn cerrar(own self):\n        return\n\nfn f(b: B):\n    b.cerrar()\n";
    let e = errores(src);
    assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
}

#[test]
fn metodos_intrinsecos_con_contrato_explicito_siguen_funcionando() {
    let src = "fn f():\n    var xs: List[String] = []\n    s = \"texto\"\n    xs.push(s)\n    print(xs.len())\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn contratos_externos_own_rechazan_transferir_un_prestamo() {
    let src = "import store\n\nextern store:\n    type Buffer\n    fn consume(value: own store.Buffer) -> Unit\n\nfn bad(value: store.Buffer):\n    store.consume(value)\n";
    let e = errores(src);
    assert!(contiene(&e, "préstamo"), "{:?}", e);
}

#[test]
fn contratos_externos_own_aceptan_transferir_el_dueno() {
    let src = "import store\n\nextern store:\n    type Buffer\n    fn consume(value: own store.Buffer) -> Unit\n\nfn good(value: own store.Buffer):\n    store.consume(value)\n";
    let e = errores(src);
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn metodo_externo_aplica_ownership_del_receptor() {
    let src = "import device\n\nextern device:\n    type Handle\n    fn create() -> device.Handle\n    fn close(self: own device.Handle) -> Unit\n\nfn bad():\n    handle = device.create()\n    handle.close()\n    handle.close()\n";
    let e = errores(src);
    assert!(contiene(&e, "se usa después de haberse movido"), "{:?}", e);
}
use super::support::{contiene, errores};
