use super::super::cfg_redirect::redirect_edge;
use super::super::{
    verify, Builder, LoanId, LocalId, OwnershipEvent, OwnershipInstruction, OwnershipOperation,
    OwnershipTerminator, PlacePath, ValueId,
};
use super::support::{branch_drop_cfg, cfg_fixture};

#[test]
fn branch_edge_can_be_split_to_end_a_loan() {
    let mut terminator = OwnershipTerminator::Branch {
        condition: ValueId(0),
        then_block: 1,
        else_block: 2,
    };
    redirect_edge(&mut terminator, 2, 3);
    assert_eq!(
        terminator,
        OwnershipTerminator::Branch {
            condition: ValueId(0),
            then_block: 1,
            else_block: 3,
        }
    );
}

#[test]
fn ownership_block_preserves_event_operation_interleaving() {
    let function = cfg_fixture();
    let mut builder = Builder::new(&function, &[], &[], &[]);
    let entry = builder.new_block();
    builder.current = Some(entry);

    let read = OwnershipEvent::Read {
        place: PlacePath::root(LocalId(0)),
    };
    let evaluate = OwnershipOperation::Evaluate(ValueId(0));
    let end = OwnershipEvent::EndBorrow { loan: LoanId(77) };
    builder.emit(read.clone());
    builder.emit_operation(evaluate.clone());
    builder.emit(end.clone());

    assert_eq!(
        builder.cfg.blocks[entry as usize].instructions,
        vec![
            OwnershipInstruction::Event(read),
            OwnershipInstruction::Operation(evaluate),
            OwnershipInstruction::Event(end),
        ],
    );
    assert_eq!(builder.cfg.blocks[entry as usize].events().count(), 2);
    assert_eq!(builder.cfg.blocks[entry as usize].operations().count(), 1);
}

#[test]
fn verifier_rejects_a_resource_not_dropped_on_every_branch() {
    let function = cfg_fixture();
    let cfg = branch_drop_cfg(&function, 0);
    let errors = verify(&function, &cfg).expect_err("la rama sin Drop debe ser rechazada");
    assert!(
        errors
            .iter()
            .any(|error| error.contains("sale del bloque 3 sin Drop")),
        "{errors:#?}"
    );
}

#[test]
fn conditional_join_drop_cleans_only_the_path_still_initialized() {
    let function = cfg_fixture();
    let cfg = branch_drop_cfg(&function, 1);
    verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn verifier_rejects_a_second_drop_after_join_cleanup() {
    let function = cfg_fixture();
    let cfg = branch_drop_cfg(&function, 2);
    let errors = verify(&function, &cfg).expect_err("un segundo Drop debe ser rechazado");
    assert!(
        errors.iter().any(|error| error.contains("doble Drop")),
        "{errors:#?}"
    );
}
