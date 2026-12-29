use super::resource_manifest::owner_identity_manifest;
use super::*;

/// Emit production C from the already verified Resource bundle. This function
/// deliberately has no frontend or source-module input: all decisions must be
/// derivable from Resource SSA, its module metadata, and the verified Drop
/// plans attached to the canonical backend bundle.
pub(super) fn emit_resource_module(
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    prelowered: Option<&crate::verified_ir::ResourceLowLevelModule>,
) -> Result<String, Vec<CodegenError>> {
    use crate::resource_ir::ResourceTypeLayoutKind;

    let frontend_layouts = resources
        .metadata
        .layouts
        .iter()
        .map(|layout| crate::verified_ir::FrontendTypeLayout {
            name: layout.name.clone(),
            generic_params: layout.generic_params.clone(),
            derives_copy: layout.derives_copy,
            kind: match &layout.kind {
                ResourceTypeLayoutKind::Struct { fields } => {
                    crate::verified_ir::FrontendTypeLayoutKind::Struct {
                        fields: fields.clone(),
                    }
                }
                ResourceTypeLayoutKind::Enum { variants } => {
                    crate::verified_ir::FrontendTypeLayoutKind::Enum {
                        variants: variants.clone(),
                    }
                }
                ResourceTypeLayoutKind::Opaque { destructor } => {
                    crate::verified_ir::FrontendTypeLayoutKind::Opaque {
                        destructor: destructor.clone(),
                    }
                }
            },
        })
        .collect::<Vec<_>>();

    let verified_layouts =
        crate::drop_glue::verify_type_layouts(&frontend_layouts).map_err(|errors| {
            errors
                .into_iter()
                .map(|message| CodegenError {
                    func: "<layouts>".into(),
                    msg: message,
                })
                .collect::<Vec<_>>()
        })?;

    // String allocations are part of the verified resource contract. Do not
    // let the C resource route silently fall back to AST-only ownership when
    // Resource SSA contains an allocated String without its canonical Drop
    // glue. The runtime representation is lg_str and its verified destructor
    // is lg_drop_str (emitted from the concrete LayoutType::String plan).
    let has_string_allocations = resources.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    crate::resource_ir::ResourceInstruction::AllocateString { .. }
                )
            })
        })
    });
    let has_string_resources = has_string_allocations
        || resources.functions.iter().any(|function| {
            function.owner_model.return_type == crate::verified_ir::Type::String
                || function
                    .locals
                    .iter()
                    .any(|(_, ty, _)| *ty == crate::verified_ir::Type::String)
        });
    if has_string_resources {
        let string_root = crate::verified_ir::LayoutType::String;
        if !plans.contains_key(&string_root) {
            return Err(vec![CodegenError {
                func: "<String>".into(),
                msg: "Resource SSA contiene AllocateString, pero falta el DropGluePlan verificado para LayoutType::String".into(),
            }]);
        }
        for function in &resources.functions {
            for block in &function.blocks {
                for instruction in &block.instructions {
                    if let crate::resource_ir::ResourceInstruction::AllocateString {
                        owner,
                        bytes,
                        byte_len,
                        capacity,
                        ..
                    } = instruction
                    {
                        if bytes.len() != *byte_len as usize
                            || *capacity < *byte_len
                            || std::str::from_utf8(bytes).is_err()
                        {
                            return Err(vec![CodegenError {
                                func: function.name.clone(),
                                msg: format!("AllocateString con payload UTF-8/longitud/capacidad inconsistente para OwnerId {:?}", owner),
                            }]);
                        }
                    }
                }
            }
        }
    }

    for function in &resources.functions {
        for block in &function.blocks {
            for instruction in &block.instructions {
                if let crate::resource_ir::ResourceInstruction::DropOwner { ty, .. } = instruction {
                    if !ty.is_resource() {
                        continue;
                    }
                    let root =
                        crate::drop_glue::layout_type_from_ir_type(ty).map_err(|message| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: message,
                            }]
                        })?;
                    let requires_drop =
                        crate::drop_glue::DropGluePlan::build(&verified_layouts, root.clone())
                            .map_err(|errors| {
                                errors
                                    .into_iter()
                                    .map(|message| CodegenError {
                                        func: function.name.clone(),
                                        msg: message,
                                    })
                                    .collect::<Vec<_>>()
                            })?
                            .is_some();
                    if requires_drop && !plans.contains_key(&root) {
                        return Err(vec![CodegenError {
                            func: function.name.clone(),
                            msg: format!("falta DropGluePlan concreto para {:?}", root),
                        }]);
                    }
                }
            }
        }
    }

    for root in plans.keys() {
        if crate::drop_glue::layout_contains_rust_native_abi(&verified_layouts, root) {
            return Err(vec![CodegenError {
                func: "<FFI Rust>".into(),
                msg: format!(
                    "el plan {:?} requiere Drop Rust nativo; debe emitirlo rustc, no el backend C",
                    root
                ),
            }]);
        }
    }
    // No existe una segunda ruta semántica basada en AST. Todo módulo que no
    // pertenezca al backend escalar low-level anterior debe ser emitido por
    // Resource SSA. Si falta lowering para cualquier operación, se rechaza
    // antes de producir C: nunca se reconstruyen moves, OwnerId ni Drop desde
    // el árbol sintáctico.
    if let Some(reason) = crate::resource_c_codegen::support_error(resources) {
        return Err(vec![CodegenError {
            func: "<Resource SSA C>".into(),
            msg: format!(
                "{}; sin fallback al AST (no existe fallback al AST)",
                reason
            ),
        }]);
    }

    let lowered_for_emission;
    let low_level = if let Some(low_level) = prelowered {
        low_level
    } else {
        // Test-only compatibility APIs may pass a verified Resource SSA
        // directly. Production always receives the prebound bundle above.
        lowered_for_emission = crate::resource_ir::lower_to_low_level(resources);
        &lowered_for_emission
    };
    let body = crate::resource_c_codegen::generate_bound(low_level).map_err(|error| {
        vec![CodegenError {
            func: error.function,
            msg: error.message,
        }]
    })?;
    let has_option_i64 = resources.functions.iter().any(|function| {
        let is_option_i64 = |ty: &crate::verified_ir::Type| {
            matches!(ty, crate::verified_ir::Type::Vega { head, args, .. } if head == "Option" && args.as_slice() == [crate::verified_ir::Type::I64])
        };
        function.values.iter().any(|value| is_option_i64(&value.ty))
            || function.locals.iter().any(|(_, ty, _)| is_option_i64(ty))
            || is_option_i64(&function.return_type)
    });
    let has_list_i64 = has_option_i64
        || resources.functions.iter().any(|function| {
            matches!(
                &function.owner_model.return_type,
                crate::verified_ir::Type::Vega { head, args, .. }
                    if head == "List" && args.as_slice() == [crate::verified_ir::Type::I64]
            ) || function.locals.iter().any(|(_, ty, _)| {
                matches!(
                    ty,
                    crate::verified_ir::Type::Vega { head, args, .. }
                        if head == "List" && args.as_slice() == [crate::verified_ir::Type::I64]
                )
            }) || function.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        instruction,
                        crate::resource_ir::ResourceInstruction::Allocate {
                            kind: crate::resource_ir::ContainerKind::List,
                            ..
                        } | crate::resource_ir::ResourceInstruction::ListClone { .. }
                            | crate::resource_ir::ResourceInstruction::ListInsert { .. }
                            | crate::resource_ir::ResourceInstruction::ListMutate { .. }
                            | crate::resource_ir::ResourceInstruction::Allocate {
                                kind: crate::resource_ir::ContainerKind::Map,
                                ..
                            }
                            | crate::resource_ir::ResourceInstruction::MapInsert { .. }
                            | crate::resource_ir::ResourceInstruction::MapRead { .. }
                            | crate::resource_ir::ResourceInstruction::MapMutate { .. }
                    )
                })
            })
        });
    fn needs_owned_string_list(ty: &crate::verified_ir::Type) -> bool {
        use crate::verified_ir::Type;
        match ty {
            Type::Vega { head, args, .. } => {
                (head == "List" && args.as_slice() == [Type::String])
                    || (head == "Map"
                        && args
                            .iter()
                            .take(2)
                            .any(|argument| *argument == Type::String))
                    || args.iter().any(needs_owned_string_list)
            }
            _ => false,
        }
    }
    let has_list_owned_str = resources.functions.iter().any(|function| {
        function
            .values
            .iter()
            .any(|value| needs_owned_string_list(&value.ty))
            || function
                .locals
                .iter()
                .any(|(_, ty, _)| needs_owned_string_list(ty))
            || needs_owned_string_list(&function.return_type)
    });
    let mut generated = String::new();
    if has_list_i64 {
        generated.push_str(RUNTIME);
        generated.push('\n');
        generated.push_str(RUNTIME_LIST_I64);
        generated.push('\n');
        generated.push_str(RUNTIME_OWNED_LIST_I64);
    } else {
        generated.push_str(RUNTIME);
    }
    if has_list_owned_str {
        generated.push('\n');
        generated.push_str(RUNTIME_LIST_OWNED_STR);
        generated.push('\n');
        generated.push_str(RUNTIME_OWNED_LIST_OWNED_STR);
    }
    generated.push_str("\n/* C generado directamente desde Resource SSA verificada. */\n");
    generated.push_str(&body);
    let external_c_records = resources
        .metadata
        .layouts
        .iter()
        .filter(|layout| {
            layout.name.contains('.')
                && matches!(
                    layout.kind,
                    crate::resource_ir::ResourceTypeLayoutKind::Struct { .. }
                )
        })
        .filter_map(|layout| {
            c_drop_symbol_for_layout(&crate::verified_ir::LayoutType::Named {
                name: layout.name.clone(),
                args: Vec::new(),
            })
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut generated = apply_verified_drop_plans(generated, plans, &external_c_records)?;
    generated.push_str(&owner_identity_manifest(resources));
    Ok(generated)
}
