use super::imports::{
    fail, field, is_supported_option_type, is_supported_result_type, result_payload_words,
    result_types, BTreeSet, FunctionEmitter, LocalId, OwnershipTerminator, Type,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_match_terminator(
        &mut self,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        match terminator {
            OwnershipTerminator::Match {
                scrutinee,
                arms,
                otherwise,
            } => {
                let ty = self.expression(*scrutinee)?.ty.clone();
                let result_match = is_supported_result_type(&ty, self.drop_plans);
                let option_match = is_supported_option_type(&ty);
                if !result_match && !option_match {
                    return Err(fail(
                        self.function,
                        "Match ASM requiere Result u Option con payload soportado",
                    ));
                }
                self.emit_expression(*scrutinee, pending_moves)?;
                let source = self.value_storage(*scrutinee)?;
                for (pattern, target) in arms {
                    let crate::verified_ir::FrontendPattern::Variant { name, args } = pattern
                    else {
                        return Err(fail(
                            self.function,
                            "Match Result ASM requiere patrones Ok/Err",
                        ));
                    };
                    let option_i64 = matches!(
                        &ty,
                        Type::Vega { head, args, .. }
                            if head == "Option" && args.as_slice() == [Type::I64]
                    );
                    if option_i64 && name == "Some" && args.len() == 1 {
                        let binding = match &args[0] {
                            crate::verified_ir::FrontendPattern::Bind(local)
                                if self.local_type(*local)?.1 == Type::I64 =>
                            {
                                Some(*local)
                            }
                            crate::verified_ir::FrontendPattern::Wildcard => None,
                            _ => {
                                return Err(fail(
                                    self.function,
                                    "Some de Option[Int] requiere binding Int o wildcard",
                                ))
                            }
                        };
                        let some = self.fresh_label("match_option_some");
                        let after_some = self.fresh_label("match_option_after_some");
                        self.line(format!("cmpq $1, {}", field(source, 0)));
                        self.line(format!("je {some}"));
                        self.line(format!("cmpq $0, {}", field(source, 0)));
                        self.line("jne .Lvega_string_invalid_owner");
                        self.line(format!("jmp {after_some}"));
                        self.label(some);
                        if let Some(local) = binding {
                            self.line(format!("movq {}, %rax", field(source, 1)));
                            self.line(format!("movq %rax, {}", field(self.frame.local(local)?, 0)));
                        }
                        self.line(format!("jmp {}", self.block_label(*target)));
                        self.label(after_some);
                        continue;
                    }
                    if option_i64 && name == "None" && args.is_empty() {
                        self.line(format!("cmpq $0, {}", field(source, 0)));
                        self.line(format!("je {}", self.block_label(*target)));
                        self.line(format!("cmpq $1, {}", field(source, 0)));
                        self.line("jne .Lvega_string_invalid_owner");
                        continue;
                    }
                    if option_i64 {
                        return Err(fail(
                            self.function,
                            "Match Option[Int] ASM solo admite Some(payload) y None",
                        ));
                    }
                    let expected = if result_match {
                        if args.len() > 1 || !matches!(name.as_str(), "Ok" | "Err") {
                            return Err(fail(self.function, "patrón Result ASM inválido"));
                        }
                        i32::from(name == "Ok")
                    } else {
                        if args.len() > 1 || !matches!(name.as_str(), "Some" | "None") {
                            return Err(fail(self.function, "patrón Option ASM inválido"));
                        }
                        i32::from(name == "Some")
                    };
                    self.line(format!("cmpq ${}, {}", expected, field(source, 0)));
                    if result_match {
                        let matched = self.fresh_label("match_result_payload");
                        let next_arm = self.fresh_label("match_result_next");
                        self.line(format!("je {matched}"));
                        self.line(format!("jmp {next_arm}"));
                        self.label(matched);
                        if let Some(crate::verified_ir::FrontendPattern::Bind(local)) = args.first()
                        {
                            let (ok_ty, err_ty) = result_types(&ty)
                                .ok_or_else(|| fail(self.function, "Result sin payloads"))?;
                            let payload_ty = if name == "Ok" { ok_ty } else { err_ty };
                            let binding_ty = &self.local_type(*local)?.1;
                            if binding_ty != payload_ty || payload_ty == &Type::Unit {
                                return Err(fail(
                                    self.function,
                                    "binding de variante Result no coincide con su payload",
                                ));
                            }
                            if payload_ty.is_copy() {
                                let width = result_payload_words(payload_ty, self.drop_plans)
                                    .ok_or_else(|| {
                                        fail(self.function, "payload Result sin layout verificado")
                                    })?;
                                let destination = self.frame.local(*local)?;
                                for index in 0..width {
                                    self.line(format!("movq {}, %rax", field(source + 8, index)));
                                    self.line(format!("movq %rax, {}", field(destination, index)));
                                }
                            }
                        } else if !matches!(
                            args.as_slice(),
                            [crate::verified_ir::FrontendPattern::Wildcard] | []
                        ) {
                            return Err(fail(
                                self.function,
                                "patrón Result ASM requiere binding o wildcard",
                            ));
                        }
                        self.line(format!("jmp {}", self.block_label(*target)));
                        self.label(next_arm);
                    } else {
                        self.line(format!("je {}", self.block_label(*target)));
                    }
                }
                self.line(format!("jmp {}", self.block_label(*otherwise)));
            }
            _ => {
                return Err(fail(
                    self.function,
                    "terminator dispatch inconsistente para Match ASM",
                ))
            }
        }
        Ok(())
    }
}
