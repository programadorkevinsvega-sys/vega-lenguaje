use super::{c_owned_type, ident, layout_type_resource_type};
pub(super) fn layout_type_c(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Unit => Some("lg_unit".into()),
        LayoutType::Bool => Some("bool".into()),
        LayoutType::I8 => Some("int8_t".into()),
        LayoutType::I16 => Some("int16_t".into()),
        LayoutType::I32 => Some("int32_t".into()),
        LayoutType::I64 => Some("int64_t".into()),
        LayoutType::U8 => Some("uint8_t".into()),
        LayoutType::U16 => Some("uint16_t".into()),
        LayoutType::U32 => Some("uint32_t".into()),
        LayoutType::U64 => Some("uint64_t".into()),
        LayoutType::F32 => Some("float".into()),
        LayoutType::F64 => Some("double".into()),
        LayoutType::Char => Some("uint32_t".into()),
        LayoutType::String => Some("lg_owned_str".into()),
        LayoutType::Named { name, args } => {
            if name == "String" && args.is_empty() {
                Some("lg_owned_str".into())
            } else if name == "List" || name == "Map" {
                let ty = layout_type_resource_type(&LayoutType::Named {
                    name: name.clone(),
                    args: args.clone(),
                })?;
                c_owned_type(&ty, None)
            } else if args.is_empty() {
                Some(format!("lg_{}", ident(name)))
            } else {
                let mut suffixes = Vec::new();
                for arg in args {
                    suffixes.push(match arg {
                        LayoutType::String => "Str".into(),
                        LayoutType::Bool => "Bool".into(),
                        LayoutType::I64 => "Int".into(),
                        LayoutType::F64 => "Float".into(),
                        LayoutType::Named { name, args } if args.is_empty() => ident(name),
                        _ => return None,
                    });
                }
                Some(format!("lg_{}_{}", ident(name), suffixes.join("_")))
            }
        }
        LayoutType::Parameter(_) | LayoutType::View => None,
    }
}

pub(super) fn layout_type_ffi_c(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::String => Some("lg_str".into()),
        LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
            Some("lg_str".into())
        }
        LayoutType::Named { name, args } => {
            let mut mangled = ident(name);
            for argument in args {
                mangled.push('_');
                mangled.push_str(&layout_type_mangle(argument)?);
            }
            Some(format!("lg_{mangled}"))
        }
        other => layout_type_c(other),
    }
}

pub(super) fn layout_type_mangle(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Unit => Some("Unit".into()),
        LayoutType::Bool => Some("Bool".into()),
        LayoutType::I64 => Some("Int".into()),
        LayoutType::String => Some("Str".into()),
        LayoutType::Named { name, args } => {
            let mut result = ident(name);
            for argument in args {
                result.push('_');
                result.push_str(&layout_type_mangle(argument)?);
            }
            Some(result)
        }
        _ => None,
    }
}

pub(super) fn layout_move_name(name: &str) -> String {
    format!("lg_move_{}", ident(name))
}

pub(super) fn layout_drop_name(name: &str) -> String {
    format!("lg_drop_{}", ident(name))
}
