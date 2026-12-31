use super::checked_index;
use crate::ownership_cfg::PlacePath;
use crate::verified_ir::{
    FrontendFunction, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutType, Type, ValueOwnership,
};

fn resolve_layout_type(
    layout_type: &LayoutType,
    generic_params: &[crate::verified_ir::LayoutGenericParameter],
    generic_args: &[Type],
    layouts: &[FrontendTypeLayout],
) -> Type {
    match layout_type {
        LayoutType::Unit => Type::Unit,
        LayoutType::Bool => Type::Bool,
        LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::I64
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64 => Type::I64,
        LayoutType::F32 | LayoutType::F64 => Type::F64,
        LayoutType::Char => Type::I64,
        LayoutType::String => Type::String,
        LayoutType::View => Type::Ref {
            kind: crate::verified_ir::BorrowKind::Shared,
            pointee: Box::new(Type::Unknown("layout view".into())),
        },
        LayoutType::Parameter(name) => generic_params
            .iter()
            .position(|parameter| parameter.name == *name)
            .and_then(|index| generic_args.get(index))
            .cloned()
            .unwrap_or_else(|| Type::Unknown(format!("generic parameter {name}"))),
        LayoutType::Named { name, args } => {
            let resolved_args: Vec<_> = args
                .iter()
                .map(|argument| {
                    resolve_layout_type(argument, generic_params, generic_args, layouts)
                })
                .collect();
            let derives_copy = layouts
                .iter()
                .find(|layout| layout.name == *name)
                .is_some_and(|layout| layout.derives_copy)
                && resolved_args.iter().all(Type::is_copy);
            Type::Vega {
                head: name.clone(),
                args: resolved_args,
                ownership: if derives_copy {
                    ValueOwnership::Copy
                } else {
                    ValueOwnership::Owned
                },
            }
        }
    }
}

pub(super) fn variant_payload_types(
    function: &FrontendFunction,
    layouts: &[FrontendTypeLayout],
    place: &PlacePath,
    variant: &str,
) -> Result<Vec<(u32, Type)>, String> {
    let Some(local) = function.locals.get(place.local.0 as usize) else {
        return Ok(Vec::new());
    };
    match &local.ty {
        Type::Vega { head, args, .. } if head == "Option" && variant == "Some" => {
            return Ok(args
                .first()
                .filter(|ty| ty.is_resource())
                .cloned()
                .map(|ty| vec![(0, ty)])
                .unwrap_or_default());
        }
        Type::Vega { head, args, .. } if head == "Result" => {
            let index = match variant {
                "Ok" => Some(0),
                "Err" => Some(1),
                _ => None,
            };
            return Ok(index
                .and_then(|index| {
                    args.get(index)
                        .filter(|ty| ty.is_resource())
                        .cloned()
                        .map(|ty| vec![(0, ty)])
                })
                .unwrap_or_default());
        }
        _ => {}
    }
    let (head, generic_args) = match &local.ty {
        Type::Vega { head, args, .. } => (head.as_str(), args.as_slice()),
        Type::Resource(head) => (head.as_str(), &[][..]),
        _ => return Ok(Vec::new()),
    };
    let Some(layout) = layouts.iter().find(|layout| layout.name == head) else {
        return Ok(Vec::new());
    };
    let FrontendTypeLayoutKind::Enum { variants } = &layout.kind else {
        return Ok(Vec::new());
    };
    let Some(selected) = variants.iter().find(|item| item.name == variant) else {
        return Ok(Vec::new());
    };
    selected
        .fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let index = checked_index(index, "payload de enum")?;
            let ty = resolve_layout_type(&field.ty, &layout.generic_params, generic_args, layouts);
            Ok((index, ty))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|fields| {
            fields
                .into_iter()
                .filter(|(_, ty)| ty.is_resource())
                .collect()
        })
}
