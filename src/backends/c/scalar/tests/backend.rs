use super::*;

#[test]
fn net_se_traduce_a_funciones_del_runtime() {
    let src = "import net\n\nfn main() -> Result[Unit, Error]:\n    srv = net.listen(\"127.0.0.1\", 9000)?\n    conn = srv.accept()?\n    req = conn.read_request()?\n    conn.respond(200, req.path)?\n    return Ok(unit)\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_net_listen("), "{}", c);
    assert!(c.contains("lg_net_accept("), "{}", c);
    assert!(c.contains("lg_net_read_request("), "{}", c);
    assert!(c.contains("lg_net_respond("), "{}", c);
    assert!(c.contains("lg_drop_Conn(&v_conn)"), "{}", c);
    assert!(c.contains("lg_drop_Listener(&v_srv)"), "{}", c);
}

#[test]
fn el_servidor_http_atiende_peticiones_reales_sin_fugas() {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::process::Stdio;
    use std::time::Duration;

    let src = include_str!("../../../../../ejemplos/servidor.lang");
    let exe = match construye_exe(src, "servidor", true) {
        Some(e) => e,
        None => return,
    };
    let mut child = Command::new(&exe)
        .env("ASAN_OPTIONS", "detect_leaks=1")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pedir = |ruta: &str| -> String {
        for _ in 0..50 {
            if let Ok(mut s) = TcpStream::connect(("127.0.0.1", 18080)) {
                s.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let req = format!("GET {} HTTP/1.1\r\nHost: prueba\r\n\r\n", ruta);
                s.write_all(req.as_bytes()).unwrap();
                let mut out = String::new();
                s.read_to_string(&mut out).ok();
                return out;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        String::new()
    };
    let r1 = pedir("/hola");
    let r2 = pedir("/otra");
    if r1.is_empty() || r2.is_empty() {
        let _ = child.kill();
    }
    let salida = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&salida.stderr).to_string();
    assert!(
        r1.contains("200 OK") && r1.contains("hola GET"),
        "{}\n{}",
        r1,
        stderr
    );
    assert!(
        r2.contains("404 Not Found") && r2.contains("no encontrado"),
        "{}\n{}",
        r2,
        stderr
    );
    assert!(salida.status.success(), "{}", stderr);
    assert!(!stderr.contains("Sanitizer"), "{}", stderr);
}

#[test]
fn genera_funciones_enums_y_match() {
    let src = "enum Forma:\n    Circulo(Int)\n    Nada\n\nfn area(f: Forma) -> Int:\n    match f:\n        Circulo(r) -> 3 * r * r\n        Nada -> 0\n\nfn main():\n    print(to_string(area(Circulo(2))))\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_Forma_mk_Circulo"), "{}", c);
    assert!(c.contains("lg_Forma_T_Nada"), "{}", c);
    assert!(c.contains("static int64_t lg_area(lg_Forma v_f)"), "{}", c);
    assert!(c.contains("int main(void)"), "{}", c);
}

#[test]
fn parametros_mut_van_por_puntero() {
    let src = "struct C:\n    n: Int\n\nfn inc(c: mut C):\n    c.n = c.n + 1\n\nfn main():\n    var c = C(0)\n    inc(mut c)\n    print(to_string(c.n))\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_C* v_c"), "{}", c);
    assert!(c.contains("(*v_c).f_n = "), "{}", c);
    assert!(c.contains("lg_inc(&v_c)"), "{}", c);
}

#[test]
fn la_interrogacion_se_traduce_a_un_return_temprano() {
    let src = "fn a() -> Result[Int, Error]:\n    return Ok(1)\n\nfn b() -> Result[Int, Error]:\n    x = a()?\n    return Ok(x)\n\nfn main():\n    print(\"ok\")\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("if (!t_1.ok) {"), "{}", c);
}

#[test]
fn los_textos_con_dueno_se_liberan_al_salir_del_ambito() {
    let src = "fn main():\n    s = \"a\" + \"b\"\n    print(s)\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("bool d_s = true;"), "{}", c);
    assert!(c.contains("if (d_s) lg_drop_str(&v_s);"), "{}", c);
}

#[test]
fn mover_una_variable_apaga_su_bandera_o_clona() {
    let src = "fn guarda(s: own String) -> Int:\n    return 1\n\nfn main():\n    s = \"a\" + \"b\"\n    n = guarda(s)\n    print(to_string(n))\n";
    let c = genera(src).expect("codegen");
    assert!(
        c.contains("(d_s ? (d_s = false, v_s) : lg_clone_str(v_s))"),
        "{}",
        c
    );
}

#[test]
fn los_structs_con_texto_tienen_drop_y_clone() {
    let src = "struct P:\n    nombre: String\n    edad: Int\n\nfn main():\n    p = P(\"a\" + \"b\", 3)\n    print(to_string(p.edad))\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_drop_P(lg_P *v)"), "{}", c);
    assert!(c.contains("lg_clone_P(lg_P v)"), "{}", c);
    assert!(c.contains("if (d_p) lg_drop_P(&v_p);"), "{}", c);
}

#[test]
fn c_y_asm_consumen_la_misma_ir_ssa_escalar() {
    let source = "fn inc(x: Int) -> Int:\n    return x + 1\n\nfn main() -> Int:\n    var total = 0\n    var i = 0\n    while i < 4:\n        i = i + 1\n        if i == 2:\n            continue\n        total = total + inc(i)\n    print(total)\n    return 0\n";
    let program = parse(source);
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");

    let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
        .unwrap_or_else(|errors| panic!("lowering verificado: {errors:#?}"));
    crate::verified_ir::verify(&module).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
        .unwrap_or_else(|errors| panic!("entrada backend común: {errors:#?}"));
    let low_level = backend.scalar_ssa().expect("SSA escalar común verificada");
    let c = generate_from_verified_backend(&backend)
        .unwrap_or_else(|errors| panic!("backend C SSA de producción: {errors:#?}"));
    let assembly = crate::asm_codegen::generate_from_verified_backend(&backend)
        .unwrap_or_else(|errors| panic!("backend ASM SSA: {errors:#?}"));

    assert!(c.contains("vega_block_"));
    assert!(c.contains("__builtin_add_overflow"));
    assert!(assembly.contains(".Lvega_"));
    assert!(assembly.contains("addq %rcx, %rax"));
    assert!(low_level.functions.iter().all(|function| {
        function
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .all(|instruction| {
                !matches!(
                    instruction.kind,
                    crate::verified_ir::InstructionKind::MoveOut { .. }
                        | crate::verified_ir::InstructionKind::Borrow { .. }
                        | crate::verified_ir::InstructionKind::Drop { .. }
                )
            })
    }));

    if Command::new("cc").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("vega_shared_scalar_ssa_{}", std::process::id(),));
    std::fs::create_dir_all(&directory).unwrap();
    let c_path = directory.join("shared_ssa.c");
    let asm_path = directory.join("shared_ssa.s");
    let c_executable = directory.join("shared_ssa_c");
    let asm_executable = directory.join("shared_ssa_asm");
    std::fs::write(&c_path, &c).unwrap();
    std::fs::write(&asm_path, &assembly).unwrap();

    let c_compile = Command::new("cc")
        .args(["-std=gnu11", "-O1", "-o"])
        .arg(&c_executable)
        .arg(&c_path)
        .output()
        .unwrap();
    assert!(
        c_compile.status.success(),
        "no se pudo compilar C SSA:\n{}",
        String::from_utf8_lossy(&c_compile.stderr)
    );
    let asm_compile = Command::new("cc")
        .arg("-o")
        .arg(&asm_executable)
        .arg(&asm_path)
        .output()
        .unwrap();
    assert!(
        asm_compile.status.success(),
        "no se pudo compilar ASM SSA:\n{}",
        String::from_utf8_lossy(&asm_compile.stderr)
    );
    let c_run = Command::new(&c_executable).output().unwrap();
    let asm_run = Command::new(&asm_executable).output().unwrap();
    assert!(
        c_run.status.success(),
        "C SSA stderr: {}",
        String::from_utf8_lossy(&c_run.stderr)
    );
    assert!(
        asm_run.status.success(),
        "ASM SSA stderr: {}",
        String::from_utf8_lossy(&asm_run.stderr)
    );
    assert_eq!(
        c_run.stdout,
        b"11\n",
        "C stdout: {:?}\n--- generated C ---\n{}\n--- generated ASM ---\n{}",
        String::from_utf8_lossy(&c_run.stdout),
        c,
        assembly,
    );
    assert_eq!(asm_run.stdout, c_run.stdout);
}

#[test]
fn los_genericos_se_monomorfizan_por_tipo() {
    let src = "fn id[T](x: own T) -> T:\n    return x\n\nfn main():\n    a = id(1)\n    b = id(\"x\" + \"y\")\n    print(to_string(a))\n    print(b)\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_id__Int("), "{}", c);
    assert!(c.contains("lg_id__Str("), "{}", c);
}

#[test]
fn structs_y_enums_genericos_crean_una_instancia_por_tipo() {
    let src = "struct Par[T]:\n    a: T\n    b: T\n\nenum Opcion[T]:\n    Alguno(T)\n    Nada\n\nfn main():\n    p = Par(1, 2)\n    q = Par(\"a\", \"b\")\n    o: Opcion[Int] = Nada\n    print(to_string(p.a))\n    print(q.a)\n";
    let c = genera(src).expect("codegen");
    assert!(c.contains("lg_Par_Int"), "{}", c);
    assert!(c.contains("lg_Par_Str"), "{}", c);
    assert!(c.contains("lg_Opcion_Int_mk_Nada"), "{}", c);
    assert!(c.contains("lg_drop_Par_Str"), "{}", c);
}

#[test]
fn un_generico_sin_pistas_de_tipo_se_informa() {
    let e = genera("fn vacia[T]() -> List[T]:\n    return []\n\nfn main():\n    x = vacia()\n    print(\"a\")\n").unwrap_err();
    assert!(
        e.iter().any(|m| m.msg.contains("no se puede inferir")),
        "{:?}",
        e
    );
}
