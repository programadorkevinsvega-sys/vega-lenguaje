use super::{resource_module_helpers::has_string_resources, CodegenError};

pub(super) fn validate_resource_input(
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<(), Vec<CodegenError>> {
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
    crate::drop_glue::verify_drop_glue_plans(&verified_layouts, plans).map_err(|errors| {
        errors
            .into_iter()
            .map(|message| CodegenError {
                func: "<Drop plans>".into(),
                msg: message,
            })
            .collect::<Vec<_>>()
    })?;

    // String allocation requires the concrete verified destructor used by the
    // generated runtime; do not recover ownership from the AST.
    if has_string_resources(resources) {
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
                    if let crate::resource_ir::ResourceInstruction {
                        kind:
                            crate::resource_ir::ResourceInstructionKind::AllocateString {
                                owner,
                                bytes,
                                byte_len,
                                capacity,
                                ..
                            },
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
                if let crate::resource_ir::ResourceInstruction {
                    kind: crate::resource_ir::ResourceInstructionKind::DropOwner { ty, .. },
                    ..
                } = instruction
                {
                    if !ty.is_resource() {
                        continue;
                    }
                    let root = crate::layout_contracts::layout_type_from_ir_type(ty).map_err(
                        |message| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: message,
                            }]
                        },
                    )?;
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
    // Unsupported Resource operations fail closed; this path has no AST
    // fallback that could reconstruct moves, OwnerIds, or Drop decisions.
    if let Some(reason) = crate::resource_c_codegen::support_error(resources) {
        return Err(vec![CodegenError {
            func: "<Resource SSA C>".into(),
            msg: format!(
                "{}; sin fallback al AST (no existe fallback al AST)",
                reason
            ),
        }]);
    }
    Ok(())
}
