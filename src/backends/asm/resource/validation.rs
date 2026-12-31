use super::imports::{validate_asm_capability_inventory, BTreeMap, LayoutType, Type};

pub(super) fn validate_resource_input(
    resources: &crate::resource_ir::ResourceSsaModule,
    drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Result<(), Vec<String>> {
    for function in &resources.functions {
        for value in &function.values {
            let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Named(name),
                arguments,
                ..
            } = &value.kind
            else {
                continue;
            };
            if name == "to_string" {
                let argument_type = (arguments.len() == 1)
                    .then(|| {
                        function
                            .values
                            .iter()
                            .find(|candidate| candidate.id == arguments[0])
                            .map(|argument| &argument.ty)
                    })
                    .flatten();
                if value.ty != Type::String
                    || (argument_type != Some(&Type::I64) && argument_type != Some(&Type::Bool))
                {
                    return Err(vec![format!(
                        "backend ASM: to_string solo tiene lowering verificado para Int y Bool; en '{}' ValueId {} contiene {:?} -> {:?}",
                        function.name, value.id.0, argument_type, value.ty
                    )]);
                }
            }
        }
    }
    let verified_layouts =
        crate::drop_glue::verify_resource_type_layouts(&resources.metadata.layouts)?;
    crate::drop_glue::verify_drop_glue_plans(&verified_layouts, drop_plans)?;
    validate_asm_capability_inventory(resources, drop_plans)?;
    if resources.metadata.declarations.iter().any(|declaration| {
        !matches!(
            declaration.kind,
            crate::resource_ir::ResourceDeclarationKind::Struct
                | crate::resource_ir::ResourceDeclarationKind::Impl
        )
    }) || !resources.metadata.borrow_contracts.is_empty()
    {
        return Err(vec![
            "backend ASM Resource solo admite Struct e implementaciones Vega verificadas; FFI y retornos prestados no tienen lowering".into(),
        ]);
    }
    Ok(())
}
