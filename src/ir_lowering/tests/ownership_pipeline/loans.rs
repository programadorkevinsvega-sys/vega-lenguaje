use super::super::lower_and_verify_source;
use super::super::ownership_pipeline_support::verified_resources;
use crate::ownership_cfg::{OwnershipEvent, OwnershipInstruction};
use crate::resource_ir::ResourceInstructionKind;

#[test]
fn source_pipeline_rejects_moves_aliases_and_use_after_move() {
    let cases = [
        (
            "read after move",
            include_str!("../../../../tests/seguridad/negativos/uso_despues_de_mover.lang"),
            "se usa después de haberse movido",
        ),
        (
            "moving a borrowed parameter",
            include_str!("../../../../tests/seguridad/negativos/mover_prestamo.lang"),
            "préstamo",
        ),
        (
            "conditional move",
            include_str!("../../../../tests/seguridad/negativos/movimiento_condicional.lang"),
            "pudo haberse movido",
        ),
        (
            "duplicate mutable alias",
            include_str!("../../../../tests/seguridad/negativos/alias_mutable.lang"),
            "aparece varias veces",
        ),
    ];
    for (case, source, expected_message) in cases {
        let errors = lower_and_verify_source(source)
            .expect_err(&format!("el pipeline debe rechazar {case}"));
        assert!(
            errors.iter().any(|error| error.contains(expected_message)),
            "{case}: se esperaba {expected_message:?}; recibido {errors:?}"
        );
    }
}

#[test]
fn source_pipeline_tracks_shared_loan_until_last_use_then_allows_mutation() {
    let source = r#"
import rust_math

extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text
    fn append_exclamation(text: mut String) -> Unit

fn main():
    var text = "before"
    borrowed = rust_math.prefix(text)
    print(borrowed)
    rust_math.append_exclamation(mut text)
"#;
    let (frontend, resources) = verified_resources(source);
    let main = frontend
        .functions
        .iter()
        .find(|f| f.name == "main")
        .unwrap();
    let borrowed = main
        .locals
        .iter()
        .find(|l| l.name == "borrowed")
        .unwrap()
        .id;
    let events = main
        .ownership_cfg
        .blocks
        .iter()
        .flat_map(|block| block.events())
        .collect::<Vec<_>>();
    let loan = events
        .iter()
        .find_map(|event| match event {
            OwnershipEvent::BorrowShared {
                loan,
                holder: Some(holder),
                ..
            } if *holder == borrowed => Some(*loan),
            _ => None,
        })
        .expect("préstamo compartido ligado al local");
    let end = events
        .iter()
        .position(|event| {
            matches!(
                event,
                OwnershipEvent::EndBorrow { loan: ended }
                    | OwnershipEvent::EndBorrowIfActive { loan: ended }
                    if *ended == loan
            )
        })
        .expect("el préstamo debe terminar");
    let last_read = events
        .iter()
        .rposition(
            |event| matches!(event, OwnershipEvent::Read { place } if place.local == borrowed),
        )
        .expect("el holder se lee antes de finalizar el préstamo");
    let mutation = events
        .iter()
        .position(|event| matches!(event, OwnershipEvent::BorrowMut { .. }))
        .expect("mutación posterior del origen");
    assert!(last_read < end && end < mutation);
    assert!(resources.functions.iter().any(|function| {
        function.blocks.iter().flat_map(|block| &block.instructions).any(
            |instruction| matches!(instruction.kind, ResourceInstructionKind::EndResourceBorrow { loan: ended, .. } if ended == loan),
        )
    }));
}

#[test]
fn source_pipeline_rejects_mutation_while_shared_loan_is_active() {
    let source = r#"
import rust_math

extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text
    fn append_exclamation(text: mut String) -> Unit

fn main():
    var text = "before"
    borrowed = rust_math.prefix(text)
    rust_math.append_exclamation(mut text)
    print(borrowed)
"#;
    let errors = lower_and_verify_source(source)
        .expect_err("la mutación no puede preceder al último uso del préstamo compartido");
    assert!(
        errors.iter().any(|error| error.contains("préstamo")),
        "{errors:?}"
    );
}

#[test]
fn source_pipeline_rejects_borrow_conflicts_across_branches_and_loops() {
    let branch = r#"
import rust_math

extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text
    fn append_exclamation(text: mut String) -> Unit

fn use_views(condition: Bool):
    var first = "first"
    var second = "second"
    borrowed = rust_math.prefix(first)
    if condition:
        borrowed = rust_math.prefix(second)
    rust_math.append_exclamation(mut first)
    rust_math.append_exclamation(mut second)
    print(borrowed)
"#;
    let errors = lower_and_verify_source(branch)
        .expect_err("la unión de ramas debe conservar el préstamo de ambos orígenes");
    assert!(
        errors.iter().any(|error| error.contains("préstamo")),
        "{errors:?}"
    );

    let loop_move = r#"
fn consume(value: own String):
    print(value)

fn main():
    var text = "loop"
    var index = 0
    while index < 2:
        consume(text)
        index = index + 1
    print(text)
"#;
    let errors = lower_and_verify_source(loop_move)
        .expect_err("el segundo paso del bucle no puede reutilizar el valor movido");
    assert!(
        errors.iter().any(|error| error.contains("movido")),
        "{errors:?}"
    );
}

#[test]
fn source_generated_cfg_rejects_early_borrow_end() {
    let source = r#"
import rust_math

extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text

fn main():
    var text = "borrow"
    borrowed = rust_math.prefix(text)
    print(borrowed)
"#;
    let (mut frontend, _) = verified_resources(source);
    let main = frontend
        .functions
        .iter_mut()
        .find(|f| f.name == "main")
        .unwrap();
    let loan = main
        .ownership_cfg
        .blocks
        .iter()
        .flat_map(|block| block.events())
        .find_map(|event| match event {
            OwnershipEvent::BorrowShared {
                loan,
                holder: Some(_),
                ..
            } => Some(*loan),
            _ => None,
        })
        .expect("préstamo compartido");
    let block = main
        .ownership_cfg
        .blocks
        .iter_mut()
        .find(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    OwnershipInstruction::Event(OwnershipEvent::EndBorrow { loan: ended })
                        | OwnershipInstruction::Event(OwnershipEvent::EndBorrowIfActive { loan: ended })
                        if *ended == loan
                )
            })
        })
        .expect("bloque con fin de préstamo");
    let end_index = block
        .instructions
        .iter()
        .position(|instruction| {
            matches!(
                instruction,
                OwnershipInstruction::Event(OwnershipEvent::EndBorrow { loan: ended })
                    | OwnershipInstruction::Event(OwnershipEvent::EndBorrowIfActive { loan: ended })
                    if *ended == loan
            )
        })
        .expect("fin de préstamo");
    let end = block.instructions.remove(end_index);
    let read_index = block
        .instructions
        .iter()
        .position(|instruction| {
            matches!(
                instruction,
                OwnershipInstruction::Event(OwnershipEvent::Read { .. })
            )
        })
        .expect("lectura del holder");
    block.instructions.insert(read_index, end);
    assert!(crate::verified_ir::verify_frontend(&frontend).is_err());
}
