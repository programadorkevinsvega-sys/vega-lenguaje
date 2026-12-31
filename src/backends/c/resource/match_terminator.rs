use super::err;
use super::ident;
use super::is_option_i64;
use super::is_supported_option;
use super::local_name;
use super::option_payload_type;
use super::result_types;
use super::ssa_name;
use super::type_mangle;
use super::BTreeSet;
use super::FunctionEmitter;
use super::Result;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_match_terminator(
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

        let scrutinee_type = self.expression(*scrutinee)?.ty.clone();
        if let Some((ok_type, error_type)) = result_types(&scrutinee_type) {
            self.emit_expression(*scrutinee)?;
            let expression = self.expression(*scrutinee)?;
            let source = if let crate::resource_ir::ResourceValueOperation::Local(local) =
                &expression.kind
            {
                if expression.access == crate::resource_ir::ResourceAccess::Own {
                    ssa_name(*scrutinee)
                } else {
                    self.local_access(*local)
                }
            } else {
                self.value_slots
                    .get(scrutinee)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*scrutinee))
            };
            let mut seen_ok = false;
            let mut seen_err = false;
            let mut seen_wildcard = false;
            for (pattern, target) in arms {
                match pattern {
                    crate::verified_ir::FrontendPattern::Variant { name, args }
                        if (name == "Ok" || name == "Err") && args.len() == 1 =>
                    {
                        let (seen, payload) = if name == "Ok" {
                            (&mut seen_ok, ok_type)
                        } else {
                            (&mut seen_err, error_type)
                        };
                        if *seen {
                            return Err(err(
                                &self.source.name,
                                format!("variante Result::{} duplicada en Match", name),
                            ));
                        }
                        *seen = true;
                        match &args[0] {
                            crate::verified_ir::FrontendPattern::Bind(local) => {
                                if self.local_type(*local)?.0 != payload {
                                    return Err(err(
                                        &self.source.name,
                                        format!(
                                            "binding de Result::{} tiene tipo incompatible",
                                            name
                                        ),
                                    ));
                                }
                            }
                            crate::verified_ir::FrontendPattern::Wildcard => {}
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    format!("patrón Result::{} no soportado", name),
                                ));
                            }
                        }
                        let condition = if name == "Ok" {
                            format!("{}.ok", source)
                        } else {
                            format!("(!{}.ok)", source)
                        };
                        self.output.push_str(&format!(
                            "    if ({}) goto vega_block_{};\n",
                            condition, target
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
                            "patrones Match duplicados o no soportados para Result",
                        ));
                    }
                }
            }
            self.output
                .push_str(&format!("    goto vega_block_{};\n", otherwise));
        } else if is_option_i64(&scrutinee_type) {
            self.emit_option_i64_match(terminator)?;
        } else if let Some(payload_type) = option_payload_type(&scrutinee_type)
            .filter(|_| is_supported_option(&scrutinee_type))
            .cloned()
        {
            self.emit_expression(*scrutinee)?;
            let expression = self.expression(*scrutinee)?;
            let source = if let crate::resource_ir::ResourceValueOperation::Local(local) =
                &expression.kind
            {
                if expression.access == crate::resource_ir::ResourceAccess::Own {
                    ssa_name(*scrutinee)
                } else {
                    self.local_access(*local)
                }
            } else {
                self.value_slots
                    .get(scrutinee)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*scrutinee))
            };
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
                            crate::verified_ir::FrontendPattern::Bind(local)
                                if self.local_type(*local)?.0 == &payload_type => {}
                            crate::verified_ir::FrontendPattern::Wildcard => {}
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "binding Some incompatible con Option payload",
                                ))
                            }
                        }
                        self.output.push_str(&format!(
                            "    if ({}.is_some) goto vega_block_{};\n",
                            source, target
                        ));
                    }
                    crate::verified_ir::FrontendPattern::Variant { name, args }
                        if name == "None" && args.is_empty() && !seen_none =>
                    {
                        seen_none = true;
                        self.output.push_str(&format!(
                            "    if (!{}.is_some) goto vega_block_{};\n",
                            source, target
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
                            "patrones Option duplicados o no soportados",
                        ))
                    }
                }
            }
            self.output
                .push_str(&format!("    goto vega_block_{};\n", otherwise));
        } else if let Some(enum_layout) = self.layouts.iter().find(|layout| {
            Some(layout.name.as_str()) == type_mangle(&scrutinee_type).as_deref()
                && matches!(
                    layout.kind,
                    crate::verified_ir::FrontendTypeLayoutKind::Enum { .. }
                )
        }) {
            self.emit_expression(*scrutinee)?;
            let expression = self.expression(*scrutinee)?;
            let enum_source = if let crate::resource_ir::ResourceValueOperation::Local(local) =
                &expression.kind
            {
                if expression.access == crate::resource_ir::ResourceAccess::Own {
                    ssa_name(*scrutinee)
                } else {
                    self.local_access(*local)
                }
            } else {
                self.value_slots
                    .get(scrutinee)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*scrutinee))
            };
            let crate::verified_ir::FrontendTypeLayoutKind::Enum { variants } = &enum_layout.kind
            else {
                unreachable!()
            };
            let mut seen = BTreeSet::new();
            let mut wildcard = false;
            for (pattern, target) in arms {
                match pattern {
                    crate::verified_ir::FrontendPattern::Variant { name, args } => {
                        let Some(variant) = variants.iter().find(|variant| variant.name == *name)
                        else {
                            return Err(err(
                                &self.source.name,
                                format!("variante enum desconocida {name}"),
                            ));
                        };
                        if !seen.insert(name) || args.len() != variant.fields.len() {
                            return Err(err(
                                &self.source.name,
                                "patrón enum duplicado o aridad incompatible",
                            ));
                        }
                        self.output.push_str(&format!(
                            "    if ({}.tag == lg_{}_T_{}) goto vega_block_{};\n",
                            enum_source,
                            enum_layout.name,
                            ident(name),
                            target
                        ));
                    }
                    crate::verified_ir::FrontendPattern::Wildcard if !wildcard => {
                        wildcard = true;
                        self.output
                            .push_str(&format!("    goto vega_block_{};\n", target));
                    }
                    _ => return Err(err(&self.source.name, "patrón enum no soportado")),
                }
            }
            self.output
                .push_str(&format!("    goto vega_block_{};\n", otherwise));
        } else {
            return Err(err(
                &self.source.name,
                "Match C requiere Option[Int], Result o enum con layout verificado",
            ));
        }
        Ok(())
    }
}
