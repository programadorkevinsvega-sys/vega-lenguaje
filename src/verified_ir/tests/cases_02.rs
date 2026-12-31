use super::{block, function, has_error, local, verified};
use crate::verified_ir::{Terminator, Type};

#[test]
fn scalar_ssa_rejects_owner_types_without_resource_ir() {
    let function = function(
        "scalar",
        vec![],
        Type::Unit,
        vec![local("text", Type::String, true)],
        vec![block(0, vec![], Terminator::Return(None))],
    );
    assert!(has_error(
        verified(function),
        "no está admitido en Scalar SSA"
    ));
}

#[test]
fn scalar_ssa_rejects_reference_storage() {
    let function = function(
        "scalar",
        vec![],
        Type::Unit,
        vec![local(
            "view",
            Type::Ref {
                kind: crate::verified_ir::BorrowKind::Shared,
                pointee: Box::new(Type::String),
            },
            false,
        )],
        vec![block(0, vec![], Terminator::Return(None))],
    );
    assert!(has_error(
        verified(function),
        "no puede almacenar Unit ni referencias"
    ));
}
