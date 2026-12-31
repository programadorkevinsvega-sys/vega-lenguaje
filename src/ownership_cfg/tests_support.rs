use super::super::{
    FrontendExpression, FrontendExpressionKind, FrontendFunction, FrontendPattern,
    FrontendStatement, FrontendStatementKind, LocalId, OwnershipBlock, OwnershipCfg,
    OwnershipEvent, OwnershipInstruction, OwnershipTerminator, ParamMode, PlacePath, Type, ValueId,
};

pub(super) fn cfg_fixture() -> FrontendFunction {
    let list_ty = Type::Vega {
        head: "List".to_string(),
        args: vec![Type::I64],
        ownership: crate::frontend_model::ValueOwnership::Owned,
    };
    FrontendFunction {
        name: "cfg_fixture".to_string(),
        params: vec![
            crate::frontend_model::FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Read,
            },
            crate::frontend_model::FrontendParameter {
                local: LocalId(1),
                mode: ParamMode::Own,
            },
        ],
        generic_params: Vec::new(),
        generic_bounds: Vec::new(),
        attributes: Vec::new(),
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        locals: vec![
            crate::frontend_model::FrontendLocal {
                id: LocalId(0),
                name: "condition".to_string(),
                ty: Type::Bool,
                mutable: false,
                parameter: Some(ParamMode::Read),
            },
            crate::frontend_model::FrontendLocal {
                id: LocalId(1),
                name: "items".to_string(),
                ty: list_ty,
                mutable: true,
                parameter: Some(ParamMode::Own),
            },
            crate::frontend_model::FrontendLocal {
                id: LocalId(2),
                name: "item".to_string(),
                ty: Type::I64,
                mutable: false,
                parameter: None,
            },
        ],
        expressions: vec![
            FrontendExpression {
                id: ValueId(0),
                ty: Type::Bool,
                access: crate::frontend_model::FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            },
            FrontendExpression {
                id: ValueId(1),
                ty: Type::Vega {
                    head: "List".to_string(),
                    args: vec![Type::I64],
                    ownership: crate::frontend_model::ValueOwnership::Owned,
                },
                access: crate::frontend_model::FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
        ],
        temporary_values: Vec::new(),
        body: vec![
            FrontendStatement {
                kind: FrontendStatementKind::If {
                    branches: vec![(
                        ValueId(0),
                        vec![FrontendStatement {
                            kind: FrontendStatementKind::Evaluate(ValueId(0)),
                        }],
                    )],
                    else_body: Some(Vec::new()),
                },
            },
            FrontendStatement {
                kind: FrontendStatementKind::While {
                    condition: ValueId(0),
                    body: vec![FrontendStatement {
                        kind: FrontendStatementKind::Break,
                    }],
                },
            },
            FrontendStatement {
                kind: FrontendStatementKind::For {
                    pattern: FrontendPattern::Bind(LocalId(2)),
                    mutable: false,
                    iterable: ValueId(1),
                    body: vec![FrontendStatement {
                        kind: FrontendStatementKind::Continue,
                    }],
                },
            },
            FrontendStatement {
                kind: FrontendStatementKind::Match {
                    scrutinee: ValueId(0),
                    arms: vec![
                        (FrontendPattern::Bool(true), Vec::new()),
                        (FrontendPattern::Bool(false), Vec::new()),
                    ],
                },
            },
            FrontendStatement {
                kind: FrontendStatementKind::Return(None),
            },
        ],
        ownership_cfg: OwnershipCfg::default(),
        ownership_checked: true,
    }
}

pub(super) fn branch_drop_cfg(function: &FrontendFunction, join_drop_count: usize) -> OwnershipCfg {
    let place = PlacePath::root(LocalId(1));
    let ty = function.locals[1].ty.clone();
    let join_instructions: Vec<OwnershipInstruction> = (0..join_drop_count)
        .map(|_| {
            OwnershipInstruction::Event(OwnershipEvent::Drop {
                place: place.clone(),
                ty: ty.clone(),
            })
        })
        .collect();

    OwnershipCfg {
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
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: place.clone(),
                    ty: ty.clone(),
                })],
                terminator: OwnershipTerminator::Jump(3),
            },
            OwnershipBlock {
                id: 2,
                instructions: Vec::new(),
                terminator: OwnershipTerminator::Jump(3),
            },
            OwnershipBlock {
                id: 3,
                instructions: join_instructions,
                terminator: OwnershipTerminator::Return(None),
            },
        ],
    }
}
