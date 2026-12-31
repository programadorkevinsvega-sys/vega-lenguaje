use super::{
    apply_verified_drop_plans, c_drop_symbol_for_layout,
    resource_manifest::owner_identity_manifest, CodegenError, RUNTIME, RUNTIME_LIST_I64,
    RUNTIME_LIST_OWNED_STR, RUNTIME_OWNED_LIST_I64, RUNTIME_OWNED_LIST_OWNED_STR,
};

pub(super) fn assemble_resource_module(
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    body: String,
) -> Result<String, Vec<CodegenError>> {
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
                        crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::Allocate {
                                kind: crate::resource_ir::ContainerKind::List,
                                ..
                            },
                            ..
                        } | crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::ListClone { .. },
                            ..
                        } | crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::ListInsert { .. },
                            ..
                        } | crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::ListMutate { .. },
                            ..
                        } | crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::Allocate {
                                kind: crate::resource_ir::ContainerKind::Map,
                                ..
                            },
                            ..
                        } | crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::MapInsert { .. },
                            ..
                        } | crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::MapRead { .. },
                            ..
                        } | crate::resource_ir::ResourceInstruction {
                            kind: crate::resource_ir::ResourceInstructionKind::MapMutate { .. },
                            ..
                        }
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
