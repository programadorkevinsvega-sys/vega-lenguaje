use super::super::transfer_event::transfer_event;
use super::super::{
    lower_function, verify, FlowState, FrontendBorrowContract, FrontendExpression,
    FrontendExpressionKind, FrontendFunction, FrontendStatement, FrontendStatementKind, LocalId,
    OwnershipCfg, OwnershipEvent, OwnershipTerminator, ParamMode, PlacePath, PlaceState, Type,
    ValueId,
};
use super::support::cfg_fixture;

#[test]
fn lowers_if_match_while_for_break_continue_and_return_to_real_cfg() {
    let function = cfg_fixture();
    let cfg = lower_function(&function, &[], &[]).expect("CFG lowering");
    assert!(cfg
        .blocks
        .iter()
        .any(|block| matches!(&block.terminator, OwnershipTerminator::Branch { .. })));
    assert!(cfg
        .blocks
        .iter()
        .any(|block| matches!(&block.terminator, OwnershipTerminator::Match { .. })));
    assert!(cfg
        .blocks
        .iter()
        .any(|block| matches!(&block.terminator, OwnershipTerminator::ForNext { .. })));
    assert!(cfg
        .blocks
        .iter()
        .any(|block| matches!(&block.terminator, OwnershipTerminator::Return(_))));
    assert!(
        cfg.blocks
            .iter()
            .filter(|block| matches!(&block.terminator, OwnershipTerminator::Jump(_)))
            .count()
            >= 2
    );
    verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn verifier_rejects_move_from_read_or_mut_parameter() {
    let function = cfg_fixture();
    let mut state = FlowState::default();
    state
        .places
        .insert(PlacePath::root(LocalId(0)), PlaceState::Initialized);
    let mut errors = Vec::new();
    transfer_event(
        &function,
        0,
        0,
        &OwnershipEvent::Move {
            place: PlacePath::root(LocalId(0)),
        },
        &mut state,
        &mut errors,
    );
    assert!(
        errors
            .iter()
            .any(|error| error.contains("parámetro prestado")),
        "{errors:#?}"
    );
}

#[test]
fn persistent_loan_ends_after_its_holder_last_use() {
    let string_ty = Type::String;
    let view_ty = Type::Ref {
        kind: crate::frontend_model::BorrowKind::Shared,
        pointee: Box::new(Type::String),
    };
    let borrow_contract = FrontendBorrowContract {
        callee: "rust_math::borrow_text".to_string(),
        params: vec!["source".to_string()],
        return_origin: "source".to_string(),
    };
    let caller = FrontendFunction {
        name: "caller".to_string(),
        params: vec![crate::frontend_model::FrontendParameter {
            local: LocalId(0),
            mode: ParamMode::Own,
        }],
        generic_params: Vec::new(),
        generic_bounds: Vec::new(),
        attributes: Vec::new(),
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        locals: vec![
            crate::frontend_model::FrontendLocal {
                id: LocalId(0),
                name: "owned".to_string(),
                ty: string_ty.clone(),
                mutable: true,
                parameter: Some(ParamMode::Own),
            },
            crate::frontend_model::FrontendLocal {
                id: LocalId(1),
                name: "view".to_string(),
                ty: view_ty.clone(),
                mutable: false,
                parameter: None,
            },
        ],
        expressions: vec![
            FrontendExpression {
                id: ValueId(0),
                ty: string_ty.clone(),
                access: crate::frontend_model::FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            },
            FrontendExpression {
                id: ValueId(1),
                ty: view_ty.clone(),
                access: crate::frontend_model::FrontendAccess::Read,
                kind: FrontendExpressionKind::Call {
                    callee: crate::frontend_model::FrontendCallable::Named(
                        "rust_math::borrow_text".to_string(),
                    ),
                    arguments: vec![ValueId(0)],
                    argument_modes: vec![ParamMode::Read],
                    expected_argument_types: vec![string_ty],
                    receiver_mode: None,
                },
            },
            FrontendExpression {
                id: ValueId(2),
                ty: view_ty.clone(),
                access: crate::frontend_model::FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
            FrontendExpression {
                id: ValueId(3),
                ty: view_ty,
                access: crate::frontend_model::FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
        ],
        temporary_values: Vec::new(),
        body: vec![
            FrontendStatement {
                kind: FrontendStatementKind::Declare {
                    local: LocalId(1),
                    value: ValueId(1),
                },
            },
            FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(2)),
            },
            FrontendStatement {
                kind: FrontendStatementKind::Evaluate(ValueId(3)),
            },
            FrontendStatement {
                kind: FrontendStatementKind::Return(None),
            },
        ],
        ownership_cfg: OwnershipCfg::default(),
        ownership_checked: true,
    };

    let cfg = lower_function(&caller, &[], std::slice::from_ref(&borrow_contract))
        .expect("CFG lowering for persistent borrow");
    let events: Vec<&OwnershipEvent> = cfg.blocks.iter().flat_map(|block| block.events()).collect();
    let borrow_index = events
        .iter()
        .position(|event| {
            matches!(
                event,
                OwnershipEvent::BorrowShared { origin, holder: Some(LocalId(1)), .. }
                    if origin == &PlacePath::root(LocalId(0))
            )
        })
        .expect("persistent borrow event");
    let read_indices: Vec<usize> = events
        .iter()
        .enumerate()
        .filter_map(|(index, event)| {
            matches!(event, OwnershipEvent::Read { place } if *place == PlacePath::root(LocalId(1)))
                .then_some(index)
        })
        .collect();
    let persistent_id = match events[borrow_index] {
        OwnershipEvent::BorrowShared { loan, .. } => *loan,
        _ => unreachable!("borrow_index always points at BorrowShared"),
    };
    let end_index = events
        .iter()
        .position(|event| {
            matches!(
                event,
                OwnershipEvent::EndBorrowIfActive { loan } if *loan == persistent_id
            )
        })
        .expect("finalización idempotente del préstamo persistente");
    assert_eq!(read_indices.len(), 2);
    assert!(borrow_index < read_indices[0]);
    assert!(
        read_indices[1] < end_index,
        "el préstamo debe terminar después del último uso"
    );
    verify(&caller, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));

    // Un contrato from también debe conservar la exclusividad de una vista
    // mutable, en lugar de convertirla silenciosamente en compartida.
    let mut mutable_caller = caller.clone();
    let mutable_view_ty = Type::Ref {
        kind: crate::frontend_model::BorrowKind::Mutable,
        pointee: Box::new(Type::String),
    };
    mutable_caller.locals[1].ty = mutable_view_ty.clone();
    mutable_caller.expressions[1].ty = mutable_view_ty.clone();
    mutable_caller.expressions[2].ty = mutable_view_ty.clone();
    mutable_caller.expressions[3].ty = mutable_view_ty;
    let mutable_cfg = lower_function(&mutable_caller, &[], std::slice::from_ref(&borrow_contract))
        .expect("CFG lowering for persistent mutable borrow");
    assert!(
        mutable_cfg
            .blocks
            .iter()
            .any(|block| block.events().any(|event| {
                matches!(
                    event,
                    OwnershipEvent::BorrowMut {
                        holder: Some(LocalId(1)),
                        ..
                    }
                )
            })),
        "la vista mutable debe crear BorrowMut"
    );
    verify(&mutable_caller, &mutable_cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
}
