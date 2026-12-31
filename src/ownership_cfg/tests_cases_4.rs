use super::super::transfer_event::transfer_event;
use super::super::{
    lower_function, verify, FlowState, FrontendExpression, FrontendExpressionKind, FrontendPattern,
    FrontendStatement, FrontendStatementKind, LoanId, LocalId, OwnershipBlock, OwnershipCfg,
    OwnershipEvent, OwnershipInstruction, OwnershipTerminator, ParamMode, PlacePath, PlaceState,
    Type, ValueId,
};
use super::support::cfg_fixture;

#[test]
fn propagation_inside_nested_for_loops_ends_iterators_before_dropping_sources() {
    let mut function = cfg_fixture();
    let option_ty = Type::Vega {
        head: "Option".to_string(),
        args: vec![Type::I64],
        ownership: crate::frontend_model::ValueOwnership::Copy,
    };
    function.locals.push(crate::frontend_model::FrontendLocal {
        id: LocalId(3),
        name: "maybe".to_string(),
        ty: option_ty.clone(),
        mutable: false,
        parameter: Some(ParamMode::Read),
    });
    function
        .params
        .push(crate::frontend_model::FrontendParameter {
            local: LocalId(3),
            mode: ParamMode::Read,
        });
    function.expressions.push(FrontendExpression {
        id: ValueId(2),
        ty: option_ty,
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
            kind: FrontendStatementKind::For {
                pattern: FrontendPattern::Wildcard,
                mutable: false,
                iterable: ValueId(1),
                body: vec![FrontendStatement {
                    kind: FrontendStatementKind::For {
                        pattern: FrontendPattern::Wildcard,
                        mutable: false,
                        iterable: ValueId(1),
                        body: vec![FrontendStatement {
                            kind: FrontendStatementKind::Evaluate(ValueId(3)),
                        }],
                    },
                }],
            },
        },
        FrontendStatement {
            kind: FrontendStatementKind::Return(None),
        },
    ];

    let cfg = lower_function(&function, &[], &[]).expect("lowering nested for with ?");
    let iterator_loans: Vec<LoanId> = cfg.blocks.iter()
            .flat_map(|block| block.events().enumerate().map(move |(index, event)| (block, index, event)))
            .filter_map(|(block, index, event)| match event {
                OwnershipEvent::BorrowShared { loan, origin, holder: None }
                    if *origin == PlacePath::root(LocalId(1))
                        && !block.events().skip(index + 1).any(|later| {
                            matches!(later, OwnershipEvent::EndBorrow { loan: ended } if ended == loan)
                        }) => Some(*loan),
                _ => None,
            })
            .collect();
    assert_eq!(
        iterator_loans.len(),
        2,
        "deben existir ambos préstamos de iterador"
    );
    let outer_loan = iterator_loans[0];
    let inner_loan = iterator_loans[1];

    let propagation = cfg
        .blocks
        .iter()
        .find(|block| matches!(block.terminator, OwnershipTerminator::Propagate { .. }))
        .expect("camino de propagación");
    let inner_end = propagation
        .events()
        .position(
            |event| matches!(event, OwnershipEvent::EndBorrow { loan } if *loan == inner_loan),
        )
        .expect("fin del préstamo del bucle interior");
    let outer_end = propagation
        .events()
        .position(
            |event| matches!(event, OwnershipEvent::EndBorrow { loan } if *loan == outer_loan),
        )
        .expect("fin del préstamo del bucle exterior");
    let drop = propagation.events().position(|event| {
            matches!(event, OwnershipEvent::Drop { place, .. } if *place == PlacePath::root(LocalId(1)))
        }).expect("destrucción del iterable");
    assert!(
        inner_end < outer_end,
        "los préstamos se cierran de dentro hacia fuera"
    );
    assert!(
        outer_end < drop,
        "todos los préstamos deben finalizar antes de Drop"
    );
    verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn init_cannot_overwrite_a_live_owned_local_without_drop() {
    let function = cfg_fixture();
    let place = PlacePath::root(LocalId(1));
    let mut state = FlowState::default();
    state.places.insert(place.clone(), PlaceState::Initialized);
    let mut errors = Vec::new();

    transfer_event(
        &function,
        0,
        0,
        &OwnershipEvent::Init {
            place: place.clone(),
        },
        &mut state,
        &mut errors,
    );

    assert!(
        errors
            .iter()
            .any(|error| error.contains("sobrescribe el recurso")),
        "una inicialización nueva no debe perder un recurso vivo: {errors:#?}"
    );
    assert_eq!(state.state_of(&place), PlaceState::Initialized);
}

#[test]
fn init_after_drop_reinitializes_owned_local() {
    let function = cfg_fixture();
    let place = PlacePath::root(LocalId(1));
    let ty = function.locals[1].ty.clone();
    let mut state = FlowState::default();
    state.places.insert(place.clone(), PlaceState::Initialized);
    let mut errors = Vec::new();

    transfer_event(
        &function,
        0,
        0,
        &OwnershipEvent::Drop {
            place: place.clone(),
            ty,
        },
        &mut state,
        &mut errors,
    );
    transfer_event(
        &function,
        0,
        1,
        &OwnershipEvent::Init {
            place: place.clone(),
        },
        &mut state,
        &mut errors,
    );

    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(state.state_of(&place), PlaceState::Initialized);
}

#[test]
fn nested_branch_move_joins_to_maybe_and_drop_cleans_the_remaining_path() {
    let function = cfg_fixture();
    let place = PlacePath::root(LocalId(1));
    let ty = function.locals[1].ty.clone();
    let cfg = OwnershipCfg {
        entry: 0,
        blocks: vec![
            OwnershipBlock {
                id: 0,
                instructions: Vec::new(),
                terminator: OwnershipTerminator::Branch {
                    condition: ValueId(0),
                    then_block: 1,
                    else_block: 2,
                },
            },
            OwnershipBlock {
                id: 1,
                instructions: Vec::new(),
                terminator: OwnershipTerminator::Branch {
                    condition: ValueId(0),
                    then_block: 3,
                    else_block: 4,
                },
            },
            OwnershipBlock {
                id: 2,
                instructions: Vec::new(),
                terminator: OwnershipTerminator::Jump(5),
            },
            OwnershipBlock {
                id: 3,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                    place: place.clone(),
                })],
                terminator: OwnershipTerminator::Jump(5),
            },
            OwnershipBlock {
                id: 4,
                instructions: Vec::new(),
                terminator: OwnershipTerminator::Jump(5),
            },
            OwnershipBlock {
                id: 5,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place,
                    ty,
                })],
                terminator: OwnershipTerminator::Return(None),
            },
        ],
    };

    verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
}
