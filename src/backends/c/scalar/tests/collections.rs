use super::*;

#[test]
fn las_listas_generan_sus_funciones_y_se_liberan() {
    let src =
        "fn main():\n    var xs: List[Int] = []\n    xs.push(1)\n    print(to_string(xs.len()))\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_List_Int_push(&v_xs, INT64_C(1))"), "{}", c);
    assert!(c.contains("lg_drop_List_Int(lg_List_Int *v)"), "{}", c);
    assert!(c.contains("uint64_t *ids;"), "{}", c);
    assert!(c.contains("l->ids[l->len] = lg_dynamic_id_next()"), "{}", c);
    assert!(c.contains("lg_runtime_retire_id(&l->ids[i])"), "{}", c);
    assert!(c.contains("if (d_xs) lg_drop_List_Int(&v_xs);"), "{}", c);
}

#[test]
fn for_sobre_listas_recorre_por_indice() {
    let src = "fn main():\n    xs = [1, 2, 3]\n    for x in xs:\n        print(to_string(x))\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("for (int64_t t_"), "{}", c);
    assert!(c.contains(".ptr["), "{}", c);
}

#[test]
fn los_mapas_generan_su_tabla_hash_y_se_liberan() {
    let src = "fn main():\n    var m: Map[String, Int] = {}\n    m[\"a\"] = 1\n    print(to_string(m.len()))\n";
    let c = genera(src).expect("codegen");
    assert!(
        c.contains("lg_Map_Str_Int_set(&v_m, lg_lit(\"a\", 1), INT64_C(1));"),
        "{}",
        c
    );
    assert!(
        c.contains("lg_drop_Map_Str_Int(lg_Map_Str_Int *v)"),
        "{}",
        c
    );
    assert!(c.contains("uint64_t key_id; uint64_t value_id;"), "{}", c);
    assert!(
        c.contains("m->ents[i].key_id = lg_dynamic_id_next()")
            || c.contains("m->ents[i].key_id = lg_dynamic_id_next()"),
        "{}",
        c
    );
    assert!(
        c.contains("lg_runtime_retire_id(&m->ents[i].key_id)"),
        "{}",
        c
    );
    assert!(
        c.contains("lg_runtime_retire_id(&m->ents[i].value_id)"),
        "{}",
        c
    );
    assert!(c.contains("if (d_m) lg_drop_Map_Str_Int(&v_m);"), "{}", c);
}

#[test]
fn las_claves_de_un_mapa_solo_pueden_ser_int_o_string() {
    let e = genera("fn main():\n    var m: Map[Bool, Int] = {}\n    print(\"a\")\n").unwrap_err();
    assert!(
        e.iter().any(|x| x.msg.contains("claves de un Map")),
        "{:?}",
        e
    );
}

#[test]
fn mapas_funcionan_y_no_tienen_fugas() {
    let src = include_str!("../../../../../ejemplos/mapas.lang");
    if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "mapas", true) {
        assert!(ok, "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
        assert_eq!(
                stdout,
                "ana: 31\ntotal: 2\ncarla no esta\nbob esta\n- ana\n- bob\nquite a bob de 25\ndos!\n2 0\ndos!\n"
            );
    }
}

#[test]
fn for_directo_sobre_un_mapa_se_informa() {
    let e =
        genera("fn main():\n    n: Map[Int, Int] = {}\n    for k in n:\n        print(\"a\")\n")
            .unwrap_err();
    assert!(
        e.iter().any(|x| x.msg.contains("solo itera sobre List")),
        "{:?}",
        e
    );
}

#[test]
fn lo_no_soportado_se_informa() {
    let e = genera("fn main():\n    f = |x| x\n    print(\"a\")\n").unwrap_err();
    assert!(
        e.iter()
            .any(|x| x.msg.contains("no está soportado") || x.msg.contains("aún no soportad")),
        "{:?}",
        e
    );
    let e2 = genera("import http\n\nfn main():\n    print(\"a\")\n").unwrap_err();
    assert!(
        e2.iter().any(|x| x.msg.contains("falta un bloque extern")),
        "{:?}",
        e2
    );
    let e3 = genera("fn f():\n    print(\"a\")\n").unwrap_err();
    assert!(
        e3.iter()
            .any(|x| x.msg.contains("no hay una función `main`")),
        "{:?}",
        e3
    );
}

#[test]
fn listas_funcionan_y_no_tienen_fugas() {
    let src = include_str!("../../../../../ejemplos/listas.lang");
    if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "listas", true) {
        assert!(ok, "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
        assert_eq!(stdout, "len: 5\nsuma: 55\n");
    }
}

#[test]
fn movimiento_parcial_de_campos_no_duplica_liberaciones() {
    let src = "struct Par:\n    a: String\n    b: String\n\nfn main():\n    var p = Par(\"primero\", \"segundo\")\n    tomar(p.a)\n    print(p.b)\n    p.a = \"reiniciado\"\n    tomar(p.a)\n\nfn tomar(texto: own String):\n    print(texto)\n";
    if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "movimiento_parcial_campos", true)
    {
        assert!(ok, "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
        assert_eq!(stdout, "primero\nsegundo\nreiniciado\n");
    }
}

#[test]
fn genericos_traits_y_metodos_por_defecto_sin_fugas() {
    let src = include_str!("../../../../../ejemplos/genericos.lang");
    if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "genericos", true) {
        assert!(ok, "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
        assert_eq!(
            stdout,
            "2,1\ny2x1\npersona anapersona ana\n5\n9\nprimero ab\n"
        );
    }
}

#[test]
fn memoria_mueve_clona_y_libera_sin_fugas() {
    let src = include_str!("../../../../../ejemplos/memoria.lang");
    if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "memoria", true) {
        assert!(ok, "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
        assert_eq!(stdout, "hola ana!\nhola bob?\n30\nx30\n");
    }
}
