use super::{
    collect_concrete_types, err, resource_layout_to_frontend, substitute_layout_type, type_mangle,
    type_to_layout, BTreeSet, HashMap, ResourceSsaFunction, Result, Type,
};
pub(super) fn specialized_layouts(
    metadata: &crate::resource_ir::ResourceModuleMetadata,
    functions: &[ResourceSsaFunction],
) -> Result<Vec<crate::verified_ir::FrontendTypeLayout>> {
    use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField};
    let generic_layouts = metadata
        .layouts
        .iter()
        .filter(|layout| !layout.generic_params.is_empty())
        .map(|layout| (layout.name.clone(), layout))
        .collect::<HashMap<_, _>>();
    let mut concrete_types = BTreeSet::new();
    for function in functions {
        collect_concrete_types(&function.return_type, &mut concrete_types);
        for (_, local_ty, _) in &function.locals {
            collect_concrete_types(local_ty, &mut concrete_types);
        }
        for value in &function.values {
            collect_concrete_types(&value.ty, &mut concrete_types);
        }
    }
    let mut output = metadata
        .layouts
        .iter()
        .filter(|layout| layout.generic_params.is_empty())
        .map(resource_layout_to_frontend)
        .collect::<Vec<_>>();
    let generic_layouts = generic_layouts
        .into_iter()
        .map(|(name, layout)| (name, resource_layout_to_frontend(layout)))
        .collect::<HashMap<_, _>>();
    let mut emitted_names = output
        .iter()
        .map(|layout| layout.name.clone())
        .collect::<BTreeSet<_>>();
    for ty in concrete_types {
        let Type::Vega { head, args, .. } = &ty else {
            continue;
        };
        let Some(layout) = generic_layouts.get(head) else {
            continue;
        };
        if layout.generic_params.len() != args.len() {
            return Err(err(
                "<layouts>",
                format!(
                    "{} espera {} argumentos genéricos, recibió {}",
                    head,
                    layout.generic_params.len(),
                    args.len()
                ),
            ));
        }
        let name = type_mangle(&ty)
            .ok_or_else(|| err("<layouts>", format!("sin nombre C para {:?}", ty)))?;
        if !emitted_names.insert(name.clone()) {
            continue;
        }
        let substitutions = layout
            .generic_params
            .iter()
            .zip(args)
            .map(|(parameter, argument)| {
                type_to_layout(argument).map(|layout| (parameter.name.clone(), layout))
            })
            .collect::<Option<HashMap<_, _>>>()
            .ok_or_else(|| {
                err(
                    "<layouts>",
                    format!("tipo no representable al especializar {}", name),
                )
            })?;
        let kind = match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => FrontendTypeLayoutKind::Struct {
                fields: fields
                    .iter()
                    .map(|field| {
                        Some(LayoutField {
                            name: field.name.clone(),
                            ty: substitute_layout_type(&field.ty, &substitutions)?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| err("<layouts>", format!("campo no concretado en {}", name)))?,
            },
            FrontendTypeLayoutKind::Enum { variants } => FrontendTypeLayoutKind::Enum {
                variants: variants
                    .iter()
                    .map(|variant| {
                        Some(crate::verified_ir::LayoutVariant {
                            name: variant.name.clone(),
                            fields: variant
                                .fields
                                .iter()
                                .map(|field| {
                                    Some(LayoutField {
                                        name: field.name.clone(),
                                        ty: substitute_layout_type(&field.ty, &substitutions)?,
                                    })
                                })
                                .collect::<Option<Vec<_>>>()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        err("<layouts>", format!("variante no concretada en {}", name))
                    })?,
            },
            FrontendTypeLayoutKind::Opaque { destructor } => FrontendTypeLayoutKind::Opaque {
                destructor: destructor.clone(),
            },
        };
        output.push(FrontendTypeLayout {
            name,
            generic_params: Vec::new(),
            derives_copy: layout.derives_copy,
            kind,
        });
    }
    output.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(output)
}
