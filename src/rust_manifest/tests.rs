use super::cargo_metadata::find_dependency;
use super::descriptors::interface_descriptor;
use super::fingerprints::{package_tree_sha256, sha256_hex};
use serde_json::{json, Value};
use std::fs;

#[test]
fn el_fingerprint_cubre_el_contenido_de_crates_path() {
    let root = std::env::temp_dir().join(format!("vega-rust-manifest-{}", std::process::id()));
    let source_dir = root.join("src");
    fs::create_dir_all(&source_dir).expect("create source tree");
    let source = source_dir.join("lib.rs");
    fs::write(&source, "pub fn value() -> i32 { 1 }").expect("write source");
    let first = package_tree_sha256(&root).expect("first fingerprint");
    fs::write(&source, "pub fn value() -> i32 { 2 }").expect("change source");
    let second = package_tree_sha256(&root).expect("second fingerprint");
    let _ = fs::remove_dir_all(&root);
    assert_ne!(
        first, second,
        "un cambio en un crate path debe invalidar su fingerprint"
    );
}

#[test]
fn calcula_fingerprint_sha256_estable() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn el_alias_cargo_usa_rename_y_normaliza_guiones() {
    let package = json!({
        "dependencies": [
            {"name": "rust-math", "rename": "rust_math", "kind": null},
            {"name": "dev-only", "rename": null, "kind": "dev"}
        ]
    });
    assert!(find_dependency(&package, "rust_math").is_some());
    assert!(find_dependency(&package, "dev_only").is_none());
}

#[test]
fn el_manifiesto_conserva_genericos_y_origen_from() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    fn prefix(text: read String) -> str from text
    fn checked(text: read String) -> Result[Int, rust_math.Failure]
fn main():
    return
"#;
    let tokens = crate::lexer::Lexer::new(source).tokenize().expect("lexer");
    let program = crate::parser::Parser::new(tokens)
        .parse_program()
        .expect("parser");
    let external = program
        .items
        .iter()
        .find_map(|item| match item {
            crate::ast::Item::Extern(external) => Some(external),
            _ => None,
        })
        .expect("extern");
    let descriptor = interface_descriptor(external);
    let functions = descriptor
        .get("functions")
        .and_then(Value::as_array)
        .expect("functions");
    assert_eq!(
        functions[0].get("from").and_then(Value::as_str),
        Some("text")
    );
    assert_eq!(
        functions[1]
            .get("return_type")
            .and_then(|ty| ty.get("arguments"))
            .and_then(Value::as_array)
            .map(Vec::len),
        Some(2)
    );
    assert!(descriptor.to_string().contains("rust_math.Failure"));
}

#[test]
fn el_manifiesto_registra_modos_de_ownership() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    type Counter
    fn read_counter(counter: read rust_math.Counter) -> Int
    fn update_counter(counter: mut rust_math.Counter) -> Unit
    fn consume_counter(counter: own rust_math.Counter) -> Int
fn main():
    return
"#;
    let tokens = crate::lexer::Lexer::new(source).tokenize().expect("lexer");
    let program = crate::parser::Parser::new(tokens)
        .parse_program()
        .expect("parser");
    let external = program
        .items
        .iter()
        .find_map(|item| match item {
            crate::ast::Item::Extern(external) => Some(external),
            _ => None,
        })
        .expect("extern");
    let descriptor = interface_descriptor(external);
    let json = descriptor.to_string();
    assert!(json.contains("read"));
    assert!(json.contains("mut"));
    assert!(json.contains("own"));
}
