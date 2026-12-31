use super::err;
use super::local_name;
use super::FunctionEmitter;
use super::Result;
use super::Type;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_option_i64_match(
        &mut self,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        let Term::Match {
            scrutinee,
            arms,
            otherwise,
        } = terminator
        else {
            return Err(err(
                &self.source.name,
                "emisor recibió un terminador distinto de Match",
            ));
        };
        self.emit_expression(*scrutinee)?;
        let mut seen_some = false;
        let mut seen_none = false;
        let mut seen_wildcard = false;
        for (pattern, target) in arms {
            match pattern {
                crate::verified_ir::FrontendPattern::Variant { name, args }
                    if name == "Some" && args.len() == 1 && !seen_some =>
                {
                    seen_some = true;
                    match &args[0] {
                        crate::verified_ir::FrontendPattern::Bind(local) => {
                            if self.local_type(*local)?.0 != &Type::I64 {
                                return Err(err(
                                    &self.source.name,
                                    "Some(value) de Option[Int] requiere binding Int",
                                ));
                            }
                            self.output.push_str(&format!(
                                            "    if (ssa_{}.is_some) {{ {} = ssa_{}.value; goto vega_block_{}; }}\n",
                                            scrutinee.0,
                                            local_name(*local),
                                            scrutinee.0,
                                            target
                                        ));
                        }
                        crate::verified_ir::FrontendPattern::Wildcard => {
                            self.output.push_str(&format!(
                                "    if (ssa_{}.is_some) goto vega_block_{};\n",
                                scrutinee.0, target
                            ));
                        }
                        _ => {
                            return Err(err(
                                &self.source.name,
                                "patrón Some no soportado para Option[Int]",
                            ));
                        }
                    }
                }
                crate::verified_ir::FrontendPattern::Variant { name, args }
                    if name == "None" && args.is_empty() && !seen_none =>
                {
                    seen_none = true;
                    self.output.push_str(&format!(
                        "    if (!ssa_{}.is_some) goto vega_block_{};\n",
                        scrutinee.0, target
                    ));
                }
                crate::verified_ir::FrontendPattern::Wildcard if !seen_wildcard => {
                    seen_wildcard = true;
                    self.output
                        .push_str(&format!("    goto vega_block_{};\n", target));
                }
                _ => {
                    return Err(err(
                        &self.source.name,
                        "patrones Match duplicados o no soportados para Option[Int]",
                    ));
                }
            }
        }
        self.output
            .push_str(&format!("    goto vega_block_{};\n", otherwise));
        Ok(())
    }
}
