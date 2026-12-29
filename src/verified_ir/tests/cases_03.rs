    #[test]
    fn rejects_duplicate_mutable_aliases_at_call_site() {
        let callee = function(
            "mutate_both",
            vec![
                Parameter {
                    local: LocalId(0),
                    mode: ParamMode::Mut,
                },
                Parameter {
                    local: LocalId(1),
                    mode: ParamMode::Mut,
                },
            ],
            Type::Unit,
            vec![
                local("left", Type::String, true),
                local("right", Type::String, true),
            ],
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
                                kind: BorrowKind::Mutable,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Mutable,
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "mutate_both".into(),
                            args: vec![ValueId(0), ValueId(0)],
                        },
                    ),
                    instruction(None, InstructionKind::EndBorrow { borrow: ValueId(0) }),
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
        assert!(has_error(result, "aliasing incompatible"));
    }

    #[test]
    fn requires_cleanup_before_unreachable_terminator() {
        let function = function(
            "abort_path",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", Type::String, true)],
            vec![block(0, vec![], Terminator::Unreachable)],
        );
        assert!(has_error(verified(function), "sin MoveOut o Drop"));
    }

    #[test]
    fn ownership_analysis_reaches_a_loop_fixed_point() {
        let function = function(
            "loop_move",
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
                block(0, vec![], Terminator::Jump(BlockId(1))),
                block(
                    1,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(2),
                        else_block: BlockId(3),
                    },
                ),
                block(
                    2,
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
                    Terminator::Jump(BlockId(1)),
                ),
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
    fn requires_explicit_integer_overflow_policy() {
        let function = function(
            "arithmetic",
            vec![],
            Type::I64,
            vec![],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::I64),
                        InstructionKind::Const {
                            value: Constant::I64(1),
                        },
                    ),
                    instruction(
                        def(1, Type::I64),
                        InstructionKind::Unary {
                            op: UnaryOp::Negate,
                            operand: ValueId(0),
                            integer_overflow: None,
                        },
                    ),
                ],
                Terminator::Return(Some(ValueId(1))),
            )],
        );
        assert!(has_error(verified(function), "política de overflow"));
    }

    #[test]
    fn rejects_unknown_call_contract() {
        let function = function(
            "main",
            vec![],
            Type::Unit,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    None,
                    InstructionKind::Call {
                        callee: "foreign".into(),
                        args: vec![],
                    },
                )],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "sin firma verificada"));
    }

    #[test]
    fn checks_own_call_consumes_the_owner() {
        let callee = function(
            "destroy",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("value", Type::String, true)],
            vec![block(
                0,
                vec![instruction(
                    None,
                    InstructionKind::Drop { local: LocalId(0) },
                )],
                Terminator::Return(None),
            )],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("value", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::String),
                        InstructionKind::MoveOut { local: LocalId(0) },
                    ),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "destroy".into(),
                            args: vec![ValueId(0)],
                        },
                    ),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(verify(&Module {
            functions: vec![callee, caller],
            frontend: None,
            resource_ssa: None,
            resource_low_level: None,
        })
        .is_ok());
    }
