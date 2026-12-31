use crate::frontend_model::LayoutType;
use std::collections::BTreeMap;

pub(super) fn builtin_arity_for_verification(name: &str) -> Option<usize> {
    match name {
        "Option" | "List" | "Future" => Some(1),
        "Result" | "Map" => Some(2),
        "Unit" | "Bool" | "Int8" | "Int16" | "Int32" | "Int" | "Int64" | "UInt8" | "UInt16"
        | "UInt32" | "UInt" | "UInt64" | "Char" | "Float32" | "Float" | "Float64" | "String"
        | "Error" | "Listener" | "Conn" => Some(0),
        _ => None,
    }
}

pub(super) fn instantiate_type(
    ty: &LayoutType,
    substitutions: &BTreeMap<String, LayoutType>,
) -> LayoutType {
    match ty {
        LayoutType::Parameter(name) => substitutions
            .get(name)
            .cloned()
            .unwrap_or_else(|| ty.clone()),
        LayoutType::Named { name, args } => LayoutType::Named {
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| instantiate_type(argument, substitutions))
                .collect(),
        },
        _ => ty.clone(),
    }
}
