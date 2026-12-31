use super::super::place_availability::ensure_place_available;
use super::super::transfer_event::transfer_event;
use super::super::{
    lower_function, verify, FlowState, FrontendExpression, FrontendExpressionKind, FrontendPattern,
    FrontendStatement, FrontendStatementKind, LocalId, OwnershipEvent, ParamMode, PlacePath,
    PlaceState, Projection, Type, ValueId,
};
use super::support::cfg_fixture;

#[test]
fn nested_variant_patterns_assume_each_variant_before_moving_payload() {
    let mut function = cfg_fixture();
    let string_ty = Type::String;
    let result_ty = Type::Vega {
        head: "Result".to_string(),
        args: vec![string_ty.clone(), string_ty.clone()],
        ownership: crate::frontend_model::ValueOwnership::Owned,
    };
    let option_ty = Type::Vega {
        head: "Option".to_string(),
        args: vec![result_ty],
        ownership: crate::frontend_model::ValueOwnership::Owned,
    };
    function.params = vec![crate::frontend_model::FrontendParameter {
        local: LocalId(0),
        mode: ParamMode::Own,
    }];
    function.locals = vec![
        crate::frontend_model::FrontendLocal {
            id: LocalId(0),
            name: "nested".to_string(),
            ty: option_ty,
            mutable: true,
            parameter: Some(ParamMode::Own),
        },
        crate::frontend_model::FrontendLocal {
            id: LocalId(1),
            name: "message".to_string(),
            ty: string_ty,
            mutable: false,
            parameter: None,
        },
    ];
    function.expressions = vec![FrontendExpression {
        id: ValueId(0),
        ty: function.locals[0].ty.clone(),
        access: crate::frontend_model::FrontendAccess::Read,
        kind: FrontendExpressionKind::Local(LocalId(0)),
    }];
    function.body = vec![FrontendStatement {
        kind: FrontendStatementKind::Match {
            scrutinee: ValueId(0),
            arms: vec![
                (
                    FrontendPattern::Variant {
                        name: "Some".to_string(),
                        args: vec![FrontendPattern::Variant {
                            name: "Err".to_string(),
                            args: vec![FrontendPattern::Bind(LocalId(1))],
                        }],
                    },
                    vec![FrontendStatement {
                        kind: FrontendStatementKind::Return(None),
                    }],
                ),
                (
                    FrontendPattern::Wildcard,
                    vec![FrontendStatement {
                        kind: FrontendStatementKind::Return(None),
                    }],
                ),
            ],
        },
    }];

    let cfg = lower_function(&function, &[], &[]).expect("nested enum pattern CFG");
    let events = cfg
        .blocks
        .iter()
        .flat_map(|block| block.events())
        .collect::<Vec<_>>();
    let root = PlacePath::root(LocalId(0));
    let some_payload = root.project(Projection::VariantField {
        variant: "Some".to_string(),
        index: 0,
    });
    let err_payload = some_payload.project(Projection::VariantField {
        variant: "Err".to_string(),
        index: 0,
    });

    let outer_assume = events
        .iter()
        .position(|event| {
            matches!(
                event,
                OwnershipEvent::AssumeVariant { place, variant }
                    if *place == root && variant == "Some"
            )
        })
        .expect("Some discriminant proof");
    let inner_assume = events
        .iter()
        .position(|event| {
            matches!(
                event,
                OwnershipEvent::AssumeVariant { place, variant }
                    if *place == some_payload && variant == "Err"
            )
        })
        .expect("Err discriminant proof");
    let payload_move = events
        .iter()
        .position(|event| {
            matches!(
                event,
                OwnershipEvent::Move { place } if *place == err_payload
            )
        })
        .expect("nested Err payload move");
    assert!(outer_assume < inner_assume && inner_assume < payload_move);
    verify(&function, &cfg).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn partial_field_move_blocks_whole_value_but_allows_other_field_and_reinit() {
    let function = cfg_fixture();
    let root = PlacePath::root(LocalId(1));
    let field_a = root.project(Projection::Field("a".to_string()));
    let field_b = root.project(Projection::Field("b".to_string()));
    let mut state = FlowState::default();
    state.places.insert(root.clone(), PlaceState::Initialized);
    let mut errors = Vec::new();
    transfer_event(
        &function,
        0,
        0,
        &OwnershipEvent::Move {
            place: field_a.clone(),
        },
        &mut state,
        &mut errors,
    );
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(!ensure_place_available(
        &state,
        &root,
        &function,
        0,
        1,
        &mut errors
    ));
    assert!(ensure_place_available(
        &state,
        &field_b,
        &function,
        0,
        2,
        &mut errors
    ));
    transfer_event(
        &function,
        0,
        3,
        &OwnershipEvent::Init { place: field_a },
        &mut state,
        &mut errors,
    );
    assert!(ensure_place_available(
        &state,
        &root,
        &function,
        0,
        4,
        &mut errors
    ));
}

#[test]
fn drop_is_conditional_for_moved_places_but_rejects_double_drop() {
    let function = cfg_fixture();
    let root = PlacePath::root(LocalId(1));
    let ty = function.locals[1].ty.clone();

    let mut moved = FlowState::default();
    moved.places.insert(root.clone(), PlaceState::Moved);
    let mut moved_errors = Vec::new();
    transfer_event(
        &function,
        0,
        0,
        &OwnershipEvent::Drop {
            place: root.clone(),
            ty: ty.clone(),
        },
        &mut moved,
        &mut moved_errors,
    );
    assert!(moved_errors.is_empty(), "{moved_errors:#?}");
    assert_eq!(moved.state_of(&root), PlaceState::Moved);

    let mut initialized = FlowState::default();
    initialized
        .places
        .insert(root.clone(), PlaceState::Initialized);
    let mut errors = Vec::new();
    let drop = OwnershipEvent::Drop {
        place: root.clone(),
        ty,
    };
    transfer_event(&function, 0, 0, &drop, &mut initialized, &mut errors);
    assert!(errors.is_empty(), "{errors:#?}");
    transfer_event(&function, 0, 1, &drop, &mut initialized, &mut errors);
    assert!(
        errors.iter().any(|error| error.contains("doble Drop")),
        "{errors:#?}"
    );
}
