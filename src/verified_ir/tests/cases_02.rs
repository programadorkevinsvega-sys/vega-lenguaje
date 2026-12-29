    #[test]
    fn rejects_mutation_while_shared_borrow_is_active() {
        let function = function(
            "change",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("replacement", Type::String, true),
            ],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Shared,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Shared,
                        },
                    ),
                    instruction(
                        def(1, Type::String),
                        InstructionKind::MoveOut { local: LocalId(0) },
                    ),
                    instruction(
                        None,
                        InstructionKind::Store {
                            local: LocalId(1),
                            value: ValueId(1),
                        },
                    ),
                    instruction(None, InstructionKind::EndBorrow { borrow: ValueId(0) }),
                    instruction(None, InstructionKind::Drop { local: LocalId(1) }),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "préstamo activo"));
    }

    #[test]
    fn rejects_borrow_sets_that_differ_at_a_join() {
        let function = function(
            "branch",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![
                block(
                    0,
                    vec![
                        instruction(
                            def(0, Type::Bool),
                            InstructionKind::Const {
                                value: Constant::Bool(true),
                            },
                        ),
                        instruction(
                            def(
                                1,
                                Type::Ref {
                                    kind: BorrowKind::Shared,
                                    pointee: Box::new(Type::String),
                                },
                            ),
                            InstructionKind::Borrow {
                                local: LocalId(0),
                                kind: BorrowKind::Shared,
                            },
                        ),
                    ],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![instruction(
                        None,
                        InstructionKind::EndBorrow { borrow: ValueId(1) },
                    )],
                    Terminator::Jump(BlockId(3)),
                ),
                block(2, vec![], Terminator::Jump(BlockId(3))),
                block(3, vec![], Terminator::Return(None)),
            ],
        );
        assert!(has_error(
            verified(function),
            "préstamos activos no coinciden"
        ));
    }

    #[test]
    fn rejects_maybe_moved_owner_after_branch() {
        let function = function(
            "branch_move",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("temporary", Type::String, true),
            ],
            vec![
                block(
                    0,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![
                        instruction(
                            def(1, Type::String),
                            InstructionKind::MoveOut { local: LocalId(0) },
                        ),
                        instruction(
                            None,
                            InstructionKind::Store {
                                local: LocalId(1),
                                value: ValueId(1),
                            },
                        ),
                        instruction(None, InstructionKind::Drop { local: LocalId(1) }),
                    ],
                    Terminator::Jump(BlockId(3)),
                ),
                block(2, vec![], Terminator::Jump(BlockId(3))),
                block(
                    3,
                    vec![instruction(
                        None,
                        InstructionKind::Drop { local: LocalId(0) },
                    )],
                    Terminator::Return(None),
                ),
            ],
        );
        assert!(has_error(verified(function), "puede estar movido"));
    }

    #[test]
    fn rejects_reference_use_after_end_borrow() {
        let callee = function(
            "read_text",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Read,
            }],
            Type::Unit,
            vec![local("text", Type::String, false)],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Shared,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Shared,
                        },
                    ),
                    instruction(None, InstructionKind::EndBorrow { borrow: ValueId(0) }),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "read_text".into(),
                            args: vec![ValueId(0)],
                        },
                    ),
                    instruction(None, InstructionKind::Drop { local: LocalId(0) }),
                ],
                Terminator::Return(None),
            )],
        );
        let result = verify(&Module {
            functions: vec![callee, caller],
            frontend: None,
            resource_ssa: None,
            resource_low_level: None,
        });
        assert!(has_error(result, "después de EndBorrow"));
    }

