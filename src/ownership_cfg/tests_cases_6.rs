use std::collections::BTreeSet;

use super::super::transfer_event::transfer_event;
use super::super::{
    lower_function, verify, ActiveLoan, FlowState, FrontendExpression, FrontendExpressionKind,
    FrontendStatement, FrontendStatementKind, LoanId, LoanKind, LocalId, OwnershipEvent,
    OwnershipTerminator, ParamMode, PlacePath, Type, ValueId,
};
use super::support::cfg_fixture;

#[test]
fn verifier_requires_try_to_split_success_and_propagation_cleanup_paths() {
    let mut function = cfg_fixture();
    let result_ty = Type::Vega {
        head: "Result".to_string(),
        args: vec![Type::I64, Type::Resource("Error".to_string())],
        ownership: crate::frontend_model::ValueOwnership::Owned,
    };
    function.locals.push(crate::frontend_model::FrontendLocal {
        id: LocalId(3),
        name: "result".to_string(),
        ty: result_ty.clone(),
        mutable: false,
        parameter: Some(ParamMode::Own),
    });
    function
        .params
        .push(crate::frontend_model::FrontendParameter {
            local: LocalId(3),
            mode: ParamMode::Own,
        });
    function.expressions.push(FrontendExpression {
        id: ValueId(2),
        ty: result_ty,
        access: crate::frontend_model::FrontendAccess::Read,
        kind: FrontendExpressionKind::Local(LocalId(3)),
    });
    function.expressions.push(FrontendExpression {
        id: ValueId(3),
        ty: Type::I64,
        access: crate::frontend_model::FrontendAccess::Read,
        kind: FrontendExpressionKind::Try(ValueId(2)),
    });
    function.body = vec![
        FrontendStatement {
            kind: FrontendStatementKind::Evaluate(ValueId(3)),
        },
        FrontendStatement {
            kind: FrontendStatementKind::Return(None),
        },
    ];
    function.temporary_values = Vec::new();

    let cfg = lower_function(&function, &[], &[]).expect("lowering ?");
    assert!(cfg
        .blocks
        .iter()
        .any(|block| matches!(&block.terminator, OwnershipTerminator::Try { .. })));
    assert!(cfg
        .blocks
        .iter()
        .any(|block| matches!(&block.terminator, OwnershipTerminator::Propagate { .. })));
    let error_block = cfg
        .blocks
        .iter()
        .find(|block| matches!(&block.terminator, OwnershipTerminator::Propagate { .. }))
        .unwrap();
    assert!(matches!(
        error_block.terminator,
        OwnershipTerminator::Propagate {
            operand: ValueId(2),
            result: ValueId(3),
            ..
        }
    ));
    assert!(error_block
        .events()
        .any(|event| matches!(event, OwnershipEvent::EndBorrow { .. })));
    verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));

    let mut mismatched = cfg.clone();
    let try_block = mismatched
        .blocks
        .iter_mut()
        .find(|block| matches!(block.terminator, OwnershipTerminator::Try { .. }))
        .unwrap();
    if let OwnershipTerminator::Try { result, .. } = &mut try_block.terminator {
        *result = ValueId(99);
    }
    assert!(verify(&function, &mismatched)
        .unwrap_err()
        .iter()
        .any(|error| error.contains("ValueId resultado")));
}

#[test]
fn end_borrow_if_active_is_safe_on_paths_without_that_loan() {
    let function = cfg_fixture();
    let mut empty = FlowState::default();
    let mut errors = Vec::new();
    transfer_event(
        &function,
        0,
        0,
        &OwnershipEvent::EndBorrowIfActive { loan: LoanId(99) },
        &mut empty,
        &mut errors,
    );
    assert!(errors.is_empty(), "{errors:#?}");

    let id = LoanId(3);
    let mut active = FlowState::default();
    active.loans.insert(
        id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
            kind: LoanKind::Shared,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([id]),
        },
    );
    transfer_event(
        &function,
        0,
        1,
        &OwnershipEvent::EndBorrowIfActive { loan: id },
        &mut active,
        &mut errors,
    );
    assert!(!active.loans.contains_key(&id));
    assert!(errors.is_empty(), "{errors:#?}");
}
