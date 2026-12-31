use super::*;

pub(super) fn emit_scalar_instruction(
    output: &mut String,
    function: &crate::verified_ir::Function,
    instruction: &crate::verified_ir::Instruction,
    value_types: &std::collections::BTreeMap<crate::verified_ir::ValueId, crate::verified_ir::Type>,
    symbols: &HashMap<String, String>,
) -> Result<(), Vec<CodegenError>> {
    use crate::verified_ir::{BinaryOp, InstructionKind as Inst, Type};
    match &instruction.kind {
        Inst::Const { value } => {
            let result = instruction.result.as_ref().ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: "Const SSA sin resultado".into(),
                }]
            })?;
            let expression = match value {
                crate::verified_ir::Constant::I64(value) => format!("INT64_C({value})"),
                crate::verified_ir::Constant::Bool(value) => value.to_string(),
                crate::verified_ir::Constant::F64Bits(_) => {
                    return Err(vec![CodegenError {
                        func: function.name.clone(),
                        msg: "Float aún no está habilitado en el backend C SSA".into(),
                    }]);
                }
            };
            output.push_str(&format!("    ssa_{} = {};\n", result.id.0, expression));
        }
        Inst::LoadCopy { local } => {
            let result = instruction.result.as_ref().ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: "LoadCopy SSA sin resultado".into(),
                }]
            })?;
            output.push_str(&format!("    ssa_{} = local_{};\n", result.id.0, local.0));
        }
        Inst::Store { local, value } => {
            output.push_str(&format!("    local_{} = ssa_{};\n", local.0, value.0));
        }
        Inst::Unary {
            op,
            operand,
            integer_overflow,
        } => {
            let result = instruction.result.as_ref().ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: "Unary SSA sin resultado".into(),
                }]
            })?;
            match op {
                crate::verified_ir::UnaryOp::Not => {
                    output.push_str(&format!("    ssa_{} = !ssa_{};\n", result.id.0, operand.0));
                }
                crate::verified_ir::UnaryOp::Negate => {
                    match integer_overflow {
                        Some(crate::verified_ir::OverflowMode::Checked) => output.push_str(
                            &format!(
                                "    if (ssa_{} == INT64_MIN) vega_scalar_overflow();\n    ssa_{} = -ssa_{};\n",
                                operand.0, result.id.0, operand.0
                            ),
                        ),
                        Some(crate::verified_ir::OverflowMode::Wrapping) => output.push_str(
                            &format!(
                                "    uint64_t wrap_{} = UINT64_C(0) - (uint64_t)ssa_{};\n    memcpy(&ssa_{}, &wrap_{}, sizeof(wrap_{}));\n",
                                result.id.0, operand.0, result.id.0, result.id.0, result.id.0
                            ),
                        ),
                        None => {
                            return Err(vec![CodegenError {
                                func: function.name.clone(),
                                msg: "negación Int requiere una política de overflow".into(),
                            }]);
                        }
                    }
                }
            }
        }
        Inst::Binary {
            op,
            left,
            right,
            semantics,
        } => {
            let result = instruction.result.as_ref().ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: "Binary SSA sin resultado".into(),
                }]
            })?;
            match op {
                BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => match semantics {
                    crate::verified_ir::BinarySemantics::Integer {
                        overflow: crate::verified_ir::OverflowMode::Checked,
                    } => {
                        let builtin = match op {
                            BinaryOp::Add => "__builtin_add_overflow",
                            BinaryOp::Subtract => "__builtin_sub_overflow",
                            BinaryOp::Multiply => "__builtin_mul_overflow",
                            _ => unreachable!(),
                        };
                        output.push_str(&format!(
                            "    if ({builtin}(ssa_{}, ssa_{}, &ssa_{})) vega_scalar_overflow();\n",
                            left.0, right.0, result.id.0
                        ));
                    }
                    crate::verified_ir::BinarySemantics::Integer {
                        overflow: crate::verified_ir::OverflowMode::Wrapping,
                    } => {
                        let operator = match op {
                            BinaryOp::Add => "+",
                            BinaryOp::Subtract => "-",
                            BinaryOp::Multiply => "*",
                            _ => unreachable!(),
                        };
                        output.push_str(&format!(
                                "    uint64_t wrap_{} = (uint64_t)ssa_{} {operator} (uint64_t)ssa_{};\n    memcpy(&ssa_{}, &wrap_{}, sizeof(wrap_{}));\n",
                                result.id.0, left.0, right.0, result.id.0, result.id.0, result.id.0
                            ));
                    }
                    _ => {
                        return Err(vec![CodegenError {
                            func: function.name.clone(),
                            msg: "aritmética Int requiere semántica de overflow explícita".into(),
                        }]);
                    }
                },
                BinaryOp::Equal => output.push_str(&format!(
                    "    ssa_{} = (ssa_{} == ssa_{});\n",
                    result.id.0, left.0, right.0
                )),
                BinaryOp::NotEqual => output.push_str(&format!(
                    "    ssa_{} = (ssa_{} != ssa_{});\n",
                    result.id.0, left.0, right.0
                )),
                BinaryOp::Less => output.push_str(&format!(
                    "    ssa_{} = (ssa_{} < ssa_{});\n",
                    result.id.0, left.0, right.0
                )),
                BinaryOp::LessEqual => output.push_str(&format!(
                    "    ssa_{} = (ssa_{} <= ssa_{});\n",
                    result.id.0, left.0, right.0
                )),
                BinaryOp::Greater => output.push_str(&format!(
                    "    ssa_{} = (ssa_{} > ssa_{});\n",
                    result.id.0, left.0, right.0
                )),
                BinaryOp::GreaterEqual => output.push_str(&format!(
                    "    ssa_{} = (ssa_{} >= ssa_{});\n",
                    result.id.0, left.0, right.0
                )),
            }
        }
        Inst::Call { callee, args } => {
            let target = symbols.get(callee).ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: format!("llamada SSA a función no declarada '{callee}'"),
                }]
            })?;
            let args = args
                .iter()
                .map(|value| format!("ssa_{}", value.0))
                .collect::<Vec<_>>()
                .join(", ");
            if let Some(result) = &instruction.result {
                output.push_str(&format!(
                    "    ssa_{} = {}({});\n",
                    result.id.0, target, args
                ));
            } else {
                output.push_str(&format!("    {}({});\n", target, args));
            }
        }
        Inst::Print { value } => match value_types.get(value) {
            Some(Type::I64) => output.push_str(&format!(
                "    printf(\"%lld\\n\", (long long)ssa_{});\n",
                value.0
            )),
            Some(Type::Bool) => output.push_str(&format!(
                "    puts(ssa_{} ? \"true\" : \"false\");\n",
                value.0
            )),
            _ => {
                return Err(vec![CodegenError {
                    func: function.name.clone(),
                    msg: format!("Print solo acepta Int/Bool; ValueId {}", value.0),
                }])
            }
        },
    }
    Ok(())
}
