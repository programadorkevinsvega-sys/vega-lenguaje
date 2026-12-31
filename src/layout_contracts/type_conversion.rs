use crate::frontend_model::{LayoutType, Type, ValueOwnership};

pub(crate) fn layout_type_from_ir_type(ty: &Type) -> Result<LayoutType, String> {
    match ty {
        Type::Unit => Ok(LayoutType::Unit),
        Type::Bool => Ok(LayoutType::Bool),
        Type::I64 => Ok(LayoutType::I64),
        Type::F64 => Ok(LayoutType::F64),
        Type::String => Ok(LayoutType::String),
        Type::Resource(name) => Ok(LayoutType::Named {
            name: name.clone(),
            args: Vec::new(),
        }),
        Type::Vega {
            head,
            args,
            ownership,
        } => {
            if *ownership == ValueOwnership::View {
                return Ok(LayoutType::View);
            }
            Ok(LayoutType::Named {
                name: head.clone(),
                args: args
                    .iter()
                    .map(layout_type_from_ir_type)
                    .collect::<Result<Vec<_>, _>>()?,
            })
        }
        Type::Ref { .. } => Ok(LayoutType::View),
        Type::Function { .. } => Err("un Drop glue no acepta un tipo Function".into()),
        Type::Unknown(name) => Err(format!("tipo desconocido '{}' en Drop glue", name)),
        Type::AnyRead => Err("AnyRead no puede tener Drop glue".into()),
    }
}
