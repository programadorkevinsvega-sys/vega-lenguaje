fn resource_terminator_error(
    resource: &ResourceSsaFunction,
    block: &crate::resource_ir::ResourceBlock,
    concrete_layouts: &[crate::resource_ir::ResourceTypeLayout],
    metadata: &crate::resource_ir::ResourceModuleMetadata,
) -> Option<String> {
    use crate::ownership_cfg::OwnershipTerminator as Term;
    match &block.terminator {
                Term::Jump(_) | Term::Branch { .. } | Term::Return(_) | Term::Unreachable => {}
                Term::Try {
                    operand,
                    error_conversion,
                    ..
                }
                | Term::Propagate {
                    operand,
                    error_conversion,
                    ..
                } => {
                    let operand_type =
                        resource_value_by_id(resource, *operand).map(|value| &value.ty);
                    let option_propagation = operand_type.is_some_and(|ty| {
                        option_payload_type(ty) == Some(&Type::I64)
                            && option_payload_type(&resource.owner_model.return_type)
                                == Some(&Type::I64)
                    });
                    let result_propagation = operand_type.is_some_and(is_supported_result)
                        && result_types(&resource.owner_model.return_type).is_some_and(
                            |(_, destination_error)| {
                                operand_type.and_then(result_types).is_some_and(
                                    |(_, source_error)| {
                                        source_error == destination_error
                                            || error_conversion.as_ref().is_some_and(|conversion| {
                                                conversion.source == *source_error
                                                    && conversion.destination == *destination_error
                                                    && metadata.from_conversions.iter().any(
                                                        |candidate| {
                                                            candidate.source == *source_error
                                                                && candidate.destination
                                                                    == *destination_error
                                                                && candidate.function
                                                                    == conversion.function
                                                        },
                                                    )
                                            })
                                    },
                                )
                            },
                        );
                    let valid_operand = option_propagation || result_propagation;
                    let valid_return = valid_operand;
                    if !valid_operand || !valid_return {
                        return Some(format!(
                            "propagación ? de '{}' requiere Result C con tipo de error compatible",
                            resource.name
                        ));
                    }
                }
                Term::Match {
                    scrutinee, arms, ..
                } => {
                    let valid = resource_value_by_id(resource, *scrutinee).is_some_and(|value| {
                        if let Some((ok_type, error_type)) = result_types(&value.ty) {
                            let mut seen_ok = false;
                            let mut seen_err = false;
                            let mut seen_wildcard = false;
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Variant { name, args }
                                    if (name == "Ok" || name == "Err") && args.len() == 1 =>
                                {
                                    let (seen, payload) = if name == "Ok" {
                                        (&mut seen_ok, ok_type)
                                    } else {
                                        (&mut seen_err, error_type)
                                    };
                                    if *seen {
                                        return false;
                                    }
                                    *seen = true;
                                    match &args[0] {
                                        crate::verified_ir::FrontendPattern::Wildcard => true,
                                        crate::verified_ir::FrontendPattern::Bind(local) => {
                                            resource
                                                .locals
                                                .get(local.0 as usize)
                                                .is_some_and(|(_, ty, _)| ty == payload)
                                        }
                                        _ => false,
                                    }
                                }
                                crate::verified_ir::FrontendPattern::Wildcard if !seen_wildcard => {
                                    seen_wildcard = true;
                                    true
                                }
                                _ => false,
                            })
                        } else if is_option_i64(&value.ty) {
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Wildcard => true,
                                crate::verified_ir::FrontendPattern::Variant { name, args } => {
                                    (name == "Some"
                                        && args.len() == 1
                                        && matches!(
                                            args.first(),
                                            Some(
                                                crate::verified_ir::FrontendPattern::Bind(_)
                                                    | crate::verified_ir::FrontendPattern::Wildcard
                                            )
                                        ))
                                        || (name == "None" && args.is_empty())
                                }
                                _ => false,
                            })
                        } else if let Some(payload) = option_payload_type(&value.ty)
                            .filter(|_| is_supported_option(&value.ty))
                        {
                            let mut seen_some = false;
                            let mut seen_none = false;
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Wildcard => true,
                                crate::verified_ir::FrontendPattern::Variant { name, args }
                                    if name == "Some" && args.len() == 1 && !seen_some =>
                                {
                                    seen_some = true;
                                    match &args[0] {
                                        crate::verified_ir::FrontendPattern::Wildcard => true,
                                        crate::verified_ir::FrontendPattern::Bind(local) => {
                                            resource
                                                .locals
                                                .get(local.0 as usize)
                                                .is_some_and(|(_, ty, _)| ty == payload)
                                        }
                                        _ => false,
                                    }
                                }
                                crate::verified_ir::FrontendPattern::Variant { name, args }
                                    if name == "None" && args.is_empty() && !seen_none =>
                                {
                                    seen_none = true;
                                    true
                                }
                                _ => false,
                            })
                        } else if let Some(enum_layout) = concrete_layouts.iter().find(|layout| {
                            Some(layout.name.as_str()) == type_mangle(&value.ty).as_deref()
                                && matches!(
                                    layout.kind,
                                    crate::resource_ir::ResourceTypeLayoutKind::Enum { .. }
                                )
                        }) {
                            let crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } =
                                &enum_layout.kind
                            else {
                                unreachable!()
                            };
                            let mut seen = BTreeSet::new();
                            arms.iter().all(|(pattern, _)| match pattern {
                                crate::verified_ir::FrontendPattern::Wildcard => true,
                                crate::verified_ir::FrontendPattern::Variant { name, args } => {
                                    let Some(variant) =
                                        variants.iter().find(|variant| variant.name == *name)
                                    else {
                                        return false;
                                    };
                                    if !seen.insert(name) || args.len() != variant.fields.len() {
                                        return false;
                                    }
                                    args.iter().zip(&variant.fields).all(|(argument, field)| {
                                        match argument {
                                            crate::verified_ir::FrontendPattern::Wildcard => true,
                                            crate::verified_ir::FrontendPattern::Bind(local) => {
                                                resource.locals.get(local.0 as usize).is_some_and(
                                                    |(_, ty, _)| {
                                                        layout_type_resource_type(&field.ty)
                                                            .as_ref()
                                                            == Some(ty)
                                                    },
                                                )
                                            }
                                            _ => false,
                                        }
                                    })
                                }
                                _ => false,
                            })
                        } else {
                            false
                        }
                    });
                    if !valid {
                        return Some(format!(
                            "Match de '{}' fuera del subconjunto Option[Int]/Result",
                            resource.name
                        ));
                    }
                }
                Term::ForNext {
                    iterable, pattern, ..
                } => {
                    let list_type =
                        resource_value_by_id(resource, *iterable).map(|value| &value.ty);
                    let element_type = list_type.and_then(list_element_type);
                    let supported_list = list_type.is_some_and(is_list_i64)
                        || element_type.is_some_and(is_nominal_owned_type);
                    let valid_pattern = match pattern {
                        crate::verified_ir::FrontendPattern::Wildcard => true,
                        crate::verified_ir::FrontendPattern::Bind(local) => resource
                            .locals
                            .get(local.0 as usize)
                            .is_some_and(|(_, ty, _)| Some(ty) == element_type),
                        _ => false,
                    };
                    let supported_strings = list_type.is_some_and(is_list_string);
                    if (!supported_list && !supported_strings) || !valid_pattern {
                        return Some(format!(
                            "ForNext de '{}' fuera del subconjunto List[Int]/List[Struct] verificado",
                            resource.name
                        ));
                    }
                }
    }
    None
}
