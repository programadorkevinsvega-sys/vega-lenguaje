use super::*;
use crate::{lexer::Lexer, parser::Parser};

fn generate_source(source: &str) -> Result<String, String> {
    let tokens = Lexer::new(source).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    generate(&program)
}

#[test]
fn genera_llamadas_rust_nativas_y_mods_de_ownership() {
    let source = r#"
import rust_math

extern "Rust" rust_math:
    type Counter
    fn add(a: Int, b: Int) -> Int
    fn new_counter(value: Int) -> rust_math.Counter
    fn read_counter(counter: read rust_math.Counter) -> Int
    fn update_counter(counter: mut rust_math.Counter, amount: Int) -> Unit
    fn consume_counter(counter: own rust_math.Counter) -> Int

fn main():
    total = rust_math.add(40, 2)
    var counter = rust_math.new_counter(total)
    before = rust_math.read_counter(counter)
    rust_math.update_counter(mut counter, 3)
    after = rust_math.read_counter(counter)
    consumed = rust_math.consume_counter(counter)
    print(before + after + consumed)
"#;
    let generated = generate_source(source).expect("backend Rust");
    assert!(generated.contains("rust_math::add(40, 2)"), "{}", generated);
    assert!(
        generated.contains("rust_math::read_counter(&(counter))"),
        "{}",
        generated
    );
    assert!(
        generated.contains("rust_math::update_counter(&mut (counter), 3)"),
        "{}",
        generated
    );
    assert!(
        generated.contains("rust_math::consume_counter(counter)"),
        "{}",
        generated
    );
    assert!(!generated.contains("extern \"C\""), "{}", generated);
}

#[test]
fn la_primera_asignacion_declara_un_binding_rust() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    fn add(left: Int, right: Int) -> Int
fn main():
    total = rust_math.add(40, 2)
    print(total)
"#;
    let generated = generate_source(source).expect("backend Rust");
    assert!(
        generated.contains("let total: i64 = rust_math::add(40, 2);"),
        "{}",
        generated
    );
}

#[test]
fn genera_metodos_con_ufcs_y_receptor_prestado_o_movido() {
    let source = r#"
import rust_math

extern "Rust" rust_math:
    type Counter
    fn new_counter(value: Int) -> rust_math.Counter
    fn value(self: read rust_math.Counter) -> Int
    fn increment(self: mut rust_math.Counter, amount: Int) -> Unit
    fn into_value(self: own rust_math.Counter) -> Int

fn main():
    var counter = rust_math.new_counter(1)
    a = counter.value()
    counter.increment(2)
    b = counter.into_value()
    print(a + b)
"#;
    let generated = generate_source(source).expect("backend Rust");
    assert!(
        generated.contains("rust_math::Counter::value(&(counter))"),
        "{}",
        generated
    );
    assert!(
        generated.contains("rust_math::Counter::increment(&mut (counter), 2)"),
        "{}",
        generated
    );
    assert!(
        generated.contains("rust_math::Counter::into_value(counter)"),
        "{}",
        generated
    );
}

#[test]
fn genera_strings_views_y_result_con_abi_rust_nativo() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
    fn consume(text: own String) -> Int
    fn checked(text: read String) -> Result[Int, rust_math.Failure]
fn main() -> Result[Unit, rust_math.Failure]:
    var text = "Vega"
    view = rust_math.prefix(text)
    print(view)
    rust_math.append(mut text)
    length = rust_math.consume(text)
    checked = rust_math.checked("Vega")?
    print(length + checked)
    return Ok(unit)
"#;
    let generated = generate_source(source).expect("backend Rust");
    assert!(
        generated.contains("fn main() -> Result<(), rust_math::Failure>"),
        "{}",
        generated
    );
    assert!(
        generated.contains("rust_math::prefix((text).as_str())"),
        "{}",
        generated
    );
    assert!(
        generated.contains("rust_math::append(&mut (text))"),
        "{}",
        generated
    );
    assert!(
        generated.contains("rust_math::consume(text)"),
        "{}",
        generated
    );
    assert!(
        generated.contains("(rust_math::checked((\"Vega\".to_string()).as_str()))?"),
        "{}",
        generated
    );
    assert!(generated.contains("Ok(())"), "{}", generated);
    assert!(!generated.contains("extern \"C\""), "{}", generated);
}

#[test]
fn rechaza_vista_rust_sin_from_y_vistas_dentro_de_result() {
    let missing_from = r#"
import rust_math
extern "Rust" rust_math:
    fn bad(text: read String) -> str
fn main():
    return
"#;
    assert!(generate_source(missing_from)
        .unwrap_err()
        .contains("debe declarar from"));

    let nested_view = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    fn bad(text: read String) -> Result[str, rust_math.Failure]
fn main():
    return
"#;
    assert!(generate_source(nested_view)
        .unwrap_err()
        .contains("no pertenece al subconjunto"));
}

#[test]
fn rechaza_funciones_externas_rust_async() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    async fn fetch_value() -> Int
fn main():
    return
"#;
    let error = generate_source(source).unwrap_err();
    assert!(error.contains("es async"), "{error}");
    assert!(
        error.contains("solo se admiten llamadas síncronas"),
        "{error}"
    );
}

#[test]
fn rechaza_metodos_externos_rust_genericos() {
    let source = r#"
import rust_math
extern "Rust" rust_math:
    type Counter
    fn transform[T](self: read rust_math.Counter, value: T) -> T
fn main():
    return
"#;
    let error = generate_source(source).unwrap_err();
    assert!(error.contains("es genérica"), "{error}");
    assert!(error.contains("falta especialización explícita"), "{error}");
}

#[test]
fn rechaza_explicitamente_programas_mixtos_c_y_rust() {
    let source = r#"
import rust_math
import c_math
extern "Rust" rust_math:
    fn add(left: Int, right: Int) -> Int
extern "C" c_math:
    fn subtract(left: Int, right: Int) -> Int
fn main():
    return
"#;
    let tokens = Lexer::new(source).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");

    let rust_error = generate(&program).unwrap_err();
    assert!(rust_error.contains("bloque declara ABI C"), "{rust_error}");

    let c_errors = crate::codegen::generate(&program).unwrap_err();
    assert!(
        c_errors.iter().any(|error| error.msg.contains("ABI Rust")
            && error.msg.contains("no puede emitirse como C")),
        "{c_errors:?}"
    );
}

#[test]
fn rechaza_layouts_y_genericos_no_soportados() {
    let layout = r#"
import rust_math
extern "Rust" rust_math:
    type Counter:
        raw: Int
fn main():
    return
"#;
    assert!(generate_source(layout)
        .unwrap_err()
        .contains("debe ser opaco"));

    let generic = r#"
import rust_math
extern "Rust" rust_math:
    fn identity[T](value: T) -> T
fn main():
    return
"#;
    assert!(generate_source(generic).unwrap_err().contains("genérica"));
}
