use super::{
    collect_concrete_types, err, substitute_layout_type, type_mangle, type_to_layout, BTreeSet,
    HashMap, ResourceSsaFunction, Result, Type,
};
pub(super) fn specialized_resource_layouts(
    metadata: &crate::resource_ir::ResourceModuleMetadata,
    functions: &[ResourceSsaFunction],
) -> Result<Vec<crate::resource_ir::ResourceTypeLayout>> {
    use crate::resource_ir::{ResourceTypeLayout, ResourceTypeLayoutKind as Kind};
    use crate::verified_ir::LayoutField;
    let generic_layouts = metadata
        .layouts
        .iter()
        .filter(|layout| !layout.generic_params.is_empty())
        .map(|layout| (layout.name.clone(), layout))
        .collect::<HashMap<_, _>>();
    let mut concrete_types = BTreeSet::new();
    for function in functions {
        collect_concrete_types(&function.return_type, &mut concrete_types);
        for (_, ty, _) in &function.locals {
            collect_concrete_types(ty, &mut concrete_types);
        }
        for value in &function.values {
            collect_concrete_types(&value.ty, &mut concrete_types);
        }
    }
    let mut output = metadata
        .layouts
        .iter()
        .filter(|layout| layout.generic_params.is_empty())
        .cloned()
        .collect::<Vec<_>>();
    let mut emitted = output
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
        if !emitted.insert(name.clone()) {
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
        let specialize_fields = |fields: &[LayoutField]| -> Result<Vec<LayoutField>> {
            fields
                .iter()
                .map(|field| {
                    Some(LayoutField {
                        name: field.name.clone(),
                        ty: substitute_layout_type(&field.ty, &substitutions)?,
                    })
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| err("<layouts>", format!("campo no concretado en {}", name)))
        };
        let kind = match &layout.kind {
            Kind::Struct { fields } => Kind::Struct {
                fields: specialize_fields(fields)?,
            },
            Kind::Enum { variants } => Kind::Enum {
                variants: variants
                    .iter()
                    .map(|variant| {
                        Some(crate::verified_ir::LayoutVariant {
                            name: variant.name.clone(),
                            fields: specialize_fields(&variant.fields).ok()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        err("<layouts>", format!("variante no concretada en {}", name))
                    })?,
            },
            Kind::Opaque { destructor } => Kind::Opaque {
                destructor: destructor.clone(),
            },
        };
        output.push(ResourceTypeLayout {
            name,
            generic_params: Vec::new(),
            derives_copy: layout.derives_copy,
            kind,
        });
    }
    Ok(output)
}
