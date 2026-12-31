use super::err;
use super::local_name;
use super::owner_kind;
use super::ssa_name;
use super::FrontendBinaryOp;
use super::FunctionEmitter;
use super::Result;
use super::Type;
use super::ValueId;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_binary_expression(
        &mut self,
        id: ValueId,
        result_type: &Type,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
    ) -> Result<()> {
        let left_expr = self.expression(left)?.clone();
        let right_expr = self.expression(right)?.clone();
        if *result_type == Type::String && op == FrontendBinaryOp::Add {
            let left_view = self.view_expression(left)?;
            let right_view = self.view_expression(right)?;
            let owner = self.owner_for(id, &Type::String)?;
            let joined = format!("joined_{}", id.0);
            self.output.push_str(&format!(
                        "    if (!lg_try_str_concat({}, {}, &{})) lg_panic(\"fallo al concatenar String\");\n",
                        left_view, right_view, joined
                    ));
            let destination = self
                .value_slots
                .get(&id)
                .copied()
                .map(local_name)
                .unwrap_or_else(|| ssa_name(id));
            self.output.push_str(&format!(
                "    {} = lg_owned_str_init({}, {}u, {}u, {}u);\n",
                destination,
                joined,
                owner.function,
                owner.index,
                owner_kind(owner.kind)
            ));
        } else if left_expr.ty == Type::String
            && right_expr.ty == Type::String
            && matches!(op, FrontendBinaryOp::Eq | FrontendBinaryOp::Ne)
        {
            let left_view = self.view_expression(left)?;
            let right_view = self.view_expression(right)?;
            let comparator = format!("lg_str_eq({}, {})", left_view, right_view);
            self.output.push_str(&format!(
                "    {} = {};\n",
                ssa_name(id),
                if op == FrontendBinaryOp::Eq {
                    comparator
                } else {
                    format!("!{}", comparator)
                }
            ));
        } else if left_expr.ty == Type::Bool && right_expr.ty == Type::Bool {
            if !matches!(op, FrontendBinaryOp::And | FrontendBinaryOp::Or) {
                return Err(err(
                    &self.source.name,
                    "operador Bool no soportado en Resource SSA C",
                ));
            }
            self.emit_expression(left)?;
            self.emit_expression(right)?;
            let operator = if op == FrontendBinaryOp::And {
                "&&"
            } else {
                "||"
            };
            self.output.push_str(&format!(
                "    {} = ssa_{} {} ssa_{};\n",
                ssa_name(id),
                left.0,
                operator,
                right.0
            ));
        } else if left_expr.ty == Type::I64 && right_expr.ty == Type::I64 {
            self.emit_expression(left)?;
            self.emit_expression(right)?;
            match op {
                FrontendBinaryOp::Add | FrontendBinaryOp::Sub | FrontendBinaryOp::Mul => {
                    let builtin = match op {
                        FrontendBinaryOp::Add => "__builtin_add_overflow",
                        FrontendBinaryOp::Sub => "__builtin_sub_overflow",
                        FrontendBinaryOp::Mul => "__builtin_mul_overflow",
                        _ => unreachable!(),
                    };
                    self.output.push_str(&format!(
                                "    if ({}(ssa_{}, ssa_{}, &{})) lg_panic(\"desbordamiento aritmetico Int\");\n",
                                builtin, left.0, right.0, ssa_name(id)
                            ));
                }
                FrontendBinaryOp::Div | FrontendBinaryOp::Rem => {
                    let operator = if op == FrontendBinaryOp::Div {
                        "/"
                    } else {
                        "%"
                    };
                    self.output.push_str(&format!(
                                "    if (ssa_{} == 0 || (ssa_{} == INT64_MIN && ssa_{} == -1)) lg_panic(\"division Int invalida\");\n    {} = ssa_{} {} ssa_{};\n",
                                right.0, left.0, right.0, ssa_name(id), left.0, operator, right.0
                            ));
                }
                FrontendBinaryOp::Eq
                | FrontendBinaryOp::Ne
                | FrontendBinaryOp::Lt
                | FrontendBinaryOp::Le
                | FrontendBinaryOp::Gt
                | FrontendBinaryOp::Ge => {
                    let operator = match op {
                        FrontendBinaryOp::Eq => "==",
                        FrontendBinaryOp::Ne => "!=",
                        FrontendBinaryOp::Lt => "<",
                        FrontendBinaryOp::Le => "<=",
                        FrontendBinaryOp::Gt => ">",
                        FrontendBinaryOp::Ge => ">=",
                        _ => unreachable!(),
                    };
                    self.output.push_str(&format!(
                        "    {} = ssa_{} {} ssa_{};\n",
                        ssa_name(id),
                        left.0,
                        operator,
                        right.0
                    ));
                }
                _ => {
                    return Err(err(
                        &self.source.name,
                        "operador Int no soportado en Resource SSA C",
                    ))
                }
            }
        } else {
            return Err(err(
                &self.source.name,
                "operación Binary no soportada en Resource SSA C",
            ));
        }
        Ok(())
    }
}
