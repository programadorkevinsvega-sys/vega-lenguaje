impl<'a> ScalarSsaLowerer<'a> {
    fn lower_expression(
        &mut self,
        block: u32,
        instruction: Option<usize>,
        source_id: ValueId,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) -> Option<ValueId> {
        if let Some(cached) = cache.get(&source_id) {
            return *cached;
        }
        let Some(expression) = self
            .source
            .expressions
            .get(source_id.0 as usize)
            .filter(|expression| expression.id == source_id)
            .cloned()
        else {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!("frontend ValueId {} does not exist", source_id.0),
            );
            return None;
        };

        if !matches!(expression.ty, Type::I64 | Type::Bool | Type::Unit) {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!(
                    "ValueId {} type {:?} is outside scalar SSA",
                    source_id.0, expression.ty
                ),
            );
            cache.insert(source_id, None);
            return None;
        }

        let result = match expression.kind {
            FrontendExpressionKind::Bool(value) => self.emit_value(
                output,
                Type::Bool,
                InstructionKind::Const {
                    value: Constant::Bool(value),
                },
            ),
            FrontendExpressionKind::I64(value) => self.emit_value(
                output,
                Type::I64,
                InstructionKind::Const {
                    value: Constant::I64(value),
                },
            ),
            FrontendExpressionKind::Local(local) => {
                self.emit_value(output, expression.ty, InstructionKind::LoadCopy { local })
            }
            FrontendExpressionKind::Unary { op, operand } => {
                let Some(operand) =
                    self.lower_expression(block, instruction, operand, output, cache)
                else {
                    cache.insert(source_id, None);
                    return None;
                };
                let (op, integer_overflow) = match op {
                    UnaryOp::Negate if expression.ty == Type::I64 => {
                        (UnaryOp::Negate, Some(OverflowMode::Checked))
                    }
                    UnaryOp::Not if expression.ty == Type::Bool => (UnaryOp::Not, None),
                    _ => {
                        self.error(
                            Some(BlockId(block)),
                            instruction,
                            "unsupported unary operation in scalar SSA",
                        );
                        cache.insert(source_id, None);
                        return None;
                    }
                };
                self.emit_value(
                    output,
                    expression.ty,
                    InstructionKind::Unary {
                        op,
                        operand,
                        integer_overflow,
                    },
                )
            }
            FrontendExpressionKind::Binary { op, left, right } => {
                let Some(left) = self.lower_expression(block, instruction, left, output, cache)
                else {
                    cache.insert(source_id, None);
                    return None;
                };
                let Some(right) = self.lower_expression(block, instruction, right, output, cache)
                else {
                    cache.insert(source_id, None);
                    return None;
                };
                let left_type = self.value_types.get(&left).cloned();
                let right_type = self.value_types.get(&right).cloned();
                let mapped = match op {
                    crate::verified_ir::FrontendBinaryOp::Add if expression.ty == Type::I64 => {
                        Some((
                            BinaryOp::Add,
                            BinarySemantics::Integer {
                                overflow: OverflowMode::Checked,
                            },
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Sub if expression.ty == Type::I64 => {
                        Some((
                            BinaryOp::Subtract,
                            BinarySemantics::Integer {
                                overflow: OverflowMode::Checked,
                            },
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Mul if expression.ty == Type::I64 => {
                        Some((
                            BinaryOp::Multiply,
                            BinarySemantics::Integer {
                                overflow: OverflowMode::Checked,
                            },
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Eq
                    | crate::verified_ir::FrontendBinaryOp::Ne
                        if left_type == right_type
                            && matches!(left_type, Some(Type::I64 | Type::Bool)) =>
                    {
                        Some((
                            if op == crate::verified_ir::FrontendBinaryOp::Eq {
                                BinaryOp::Equal
                            } else {
                                BinaryOp::NotEqual
                            },
                            BinarySemantics::Equality,
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Lt
                    | crate::verified_ir::FrontendBinaryOp::Le
                    | crate::verified_ir::FrontendBinaryOp::Gt
                    | crate::verified_ir::FrontendBinaryOp::Ge
                        if left_type == Some(Type::I64) && right_type == Some(Type::I64) =>
                    {
                        let op = match op {
                            crate::verified_ir::FrontendBinaryOp::Lt => BinaryOp::Less,
                            crate::verified_ir::FrontendBinaryOp::Le => BinaryOp::LessEqual,
                            crate::verified_ir::FrontendBinaryOp::Gt => BinaryOp::Greater,
                            crate::verified_ir::FrontendBinaryOp::Ge => BinaryOp::GreaterEqual,
                            _ => unreachable!(),
                        };
                        Some((op, BinarySemantics::IntegerComparison))
                    }
                    _ => None,
                };
                let Some((op, semantics)) = mapped else {
                    self.error(
                        Some(BlockId(block)),
                        instruction,
                        format!(
                        "binary operation {:?} is outside scalar SSA or lacks explicit semantics",
                        op
                    ),
                    );
                    cache.insert(source_id, None);
                    return None;
                };
                self.emit_value(
                    output,
                    expression.ty,
                    InstructionKind::Binary {
                        op,
                        left,
                        right,
                        semantics,
                    },
                )
            }
            FrontendExpressionKind::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } => {
                if receiver_mode.is_some()
                    || arguments.len() != argument_modes.len()
                    || arguments.len() != expected_argument_types.len()
                    || argument_modes.iter().any(|mode| *mode != ParamMode::Read)
                {
                    self.error(
                        Some(BlockId(block)),
                        instruction,
                        "call is not a direct read-only scalar call",
                    );
                    cache.insert(source_id, None);
                    return None;
                }
                let FrontendCallable::Named(name) = callee else {
                    self.error(
                        Some(BlockId(block)),
                        instruction,
                        "indirect/method calls need dedicated low-level call metadata",
                    );
                    cache.insert(source_id, None);
                    return None;
                };
                let mut args = Vec::with_capacity(arguments.len());
                for (argument, expected) in arguments.into_iter().zip(expected_argument_types) {
                    let Some(lowered) =
                        self.lower_expression(block, instruction, argument, output, cache)
                    else {
                        cache.insert(source_id, None);
                        return None;
                    };
                    if expected != Type::AnyRead
                        && self.value_types.get(&lowered) != Some(&expected)
                    {
                        self.error(
                            Some(BlockId(block)),
                            instruction,
                            format!(
                                "argument type mismatch in call '{}': expected {:?}, got {:?}",
                                name,
                                expected,
                                self.value_types.get(&lowered)
                            ),
                        );
                        cache.insert(source_id, None);
                        return None;
                    }
                    args.push(lowered);
                }
                if name == "print" {
                    if expression.ty != Type::Unit
                        || args.len() != 1
                        || !matches!(self.value_types.get(&args[0]), Some(Type::I64 | Type::Bool))
                    {
                        self.error(
                            Some(BlockId(block)),
                            instruction,
                            "print requires one Int/Bool argument and Unit result",
                        );
                        cache.insert(source_id, None);
                        return None;
                    }
                    output.push(Instruction {
                        result: None,
                        kind: InstructionKind::Print { value: args[0] },
                    });
                    None
                } else if expression.ty == Type::Unit {
                    output.push(Instruction {
                        result: None,
                        kind: InstructionKind::Call { callee: name, args },
                    });
                    None
                } else {
                    self.emit_value(
                        output,
                        expression.ty,
                        InstructionKind::Call { callee: name, args },
                    )
                }
            }
            other => {
                self.error(
                    Some(BlockId(block)),
                    instruction,
                    format!("expression {:?} has no scalar SSA lowering", other),
                );
                None
            }
        };
        cache.insert(source_id, result);
        result
    }

    fn emit_value(
        &mut self,
        output: &mut Vec<Instruction>,
        ty: Type,
        kind: InstructionKind,
    ) -> Option<ValueId> {
        let id = ValueId(self.next_value);
        let Some(next) = self.next_value.checked_add(1) else {
            self.error(None, None, "SSA ValueId space exhausted");
            return None;
        };
        self.next_value = next;
        self.value_types.insert(id, ty.clone());
        output.push(Instruction {
            result: Some(ValueDef { id, ty }),
            kind,
        });
        Some(id)
    }
}
