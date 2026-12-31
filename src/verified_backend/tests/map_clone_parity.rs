use super::{lower_source, verified_backend};
use std::process::Command;

fn compile_and_run(source: &str, extension: &str) -> String {
    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_map_clone_{}_{}",
        std::process::id(),
        NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).expect("create temporary directory");
    let result = {
        let source_path = directory.join(format!("generated.{extension}"));
        let executable = directory.join("generated");
        std::fs::write(&source_path, source).expect("write generated source");
        let compile = Command::new("cc")
            .args(["-std=gnu11", "-g"])
            .args(if extension == "c" {
                vec!["-fsanitize=address,undefined"]
            } else {
                Vec::new()
            })
            .arg("-o")
            .arg(&executable)
            .arg(&source_path)
            .output()
            .expect("run native compiler");
        assert!(
            compile.status.success(),
            "generated {extension} failed to compile: {}",
            String::from_utf8_lossy(&compile.stderr)
        );
        let run = Command::new(&executable)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .env("UBSAN_OPTIONS", "halt_on_error=1")
            .output()
            .expect("run generated binary");
        assert!(
            run.status.success(),
            "generated {extension} failed; stdout: {}; stderr: {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        String::from_utf8(run.stdout).expect("UTF-8 program output")
    };
    std::fs::remove_dir_all(&directory).expect("remove temporary directory");
    result
}

fn emit_both(source: &str) -> (String, String) {
    let backend = verified_backend(lower_source(source));
    let c = crate::codegen::generate_from_verified_backend(&backend).expect("verified C output");
    let asm =
        crate::asm_codegen::generate_from_verified_backend(&backend).expect("verified ASM output");
    (compile_and_run(&c, "c"), compile_and_run(&asm, "s"))
}

#[test]
fn mapas_example_clones_owned_string_values_and_runs_equivalently() {
    let (c_output, asm_output) = emit_both(include_str!("../../../ejemplos/mapas.lang"));
    assert_eq!(c_output, asm_output);
    assert_eq!(
        c_output,
        "ana: 31\ntotal: 2\ncarla no esta\nbob esta\n- ana\n- bob\nquite a bob de 25\ndos!\n2 0\ndos!\n"
    );
}

#[test]
fn map_int_int_clone_handles_empty_and_populated_maps_independently() {
    let source = "fn main():\n    var empty: Map[Int, Int] = {}\n    empty_copy = empty.clone()\n    print(empty_copy.len())\n    var original: Map[Int, Int] = {1: 10, 2: 20}\n    var duplicate: Map[Int, Int] = original.clone()\n    original[1] = 99\n    print(original[1])\n    print(duplicate[1])\n    moved = duplicate\n    print(moved[2])\n    print(original.len())\n    print(moved.len())\n";
    let (c_output, asm_output) = emit_both(source);
    assert_eq!(c_output, asm_output);
    assert_eq!(c_output, "0\n99\n10\n20\n2\n2\n");
}

#[test]
fn map_string_keys_clone_deeply_across_control_flow() {
    let source = "fn main():\n    var original: Map[String, Int] = {\"left\": 1, \"right\": 2}\n    var duplicate: Map[String, Int] = {}\n    if true:\n        duplicate = original.clone()\n    else:\n        duplicate = original.clone()\n    original.clear()\n    print(duplicate[\"left\"])\n    print(duplicate.len())\n";
    let (c_output, asm_output) = emit_both(source);
    assert_eq!(c_output, asm_output);
    assert_eq!(c_output, "1\n2\n");
}

#[test]
fn map_clone_rejects_nominal_values_without_a_deep_clone_hook() {
    let source = "struct Envelope:\n    text: String\n\nfn main():\n    var values: Map[Int, List[Envelope]] = {}\n    duplicate = values.clone()\n";
    let backend = verified_backend(lower_source(source));
    let c_error = crate::codegen::generate_from_verified_backend(&backend)
        .expect_err("C must reject unsupported recursive clone");
    assert!(c_error.iter().any(|error| error.msg.contains("MapClone")));
    let asm_error = crate::asm_codegen::generate_from_verified_backend(&backend)
        .expect_err("ASM must reject unsupported recursive clone");
    assert!(asm_error.iter().any(|error| error.contains("MapClone")));
}
