use super::layout_model::VerifiedTypeLayouts;
use crate::frontend_model::{FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField, LayoutType};
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn verify_fields(
    owner: &str,
    fields: &[LayoutField],
    parameters: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    let mut names = BTreeSet::new();
    for field in fields {
        if field.name.trim().is_empty() || !names.insert(field.name.clone()) {
            errors.push(format!("campo vacío o duplicado en layout '{}'", owner));
        }
        if matches!(&field.ty, LayoutType::View) {
            errors.push(format!(
                "layout '{}': el campo '{}' almacena una vista/referencia",
                owner, field.name
            ));
        }
        if let LayoutType::Parameter(name) = &field.ty {
            if !parameters.contains(name) {
                errors.push(format!(
                    "layout '{}': parámetro genérico '{}' no declarado en campo '{}'",
                    owner, name, field.name
                ));
            }
        }
    }
}

pub(super) fn valid_c_symbol(symbol: &str) -> bool {
    let mut chars = symbol.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn builtin_arity(name: &str) -> Option<usize> {
    match name {
        "Option" | "List" | "Future" => Some(1),
        "Result" | "Map" => Some(2),
        "Unit" | "Bool" | "Int8" | "Int16" | "Int32" | "Int" | "Int64" | "UInt8" | "UInt16"
        | "UInt32" | "UInt" | "UInt64" | "Char" | "Float32" | "Float" | "Float64" | "String"
        | "Error" | "Listener" | "Conn" => Some(0),
        _ => None,
    }
}

pub(super) fn validate_layout_type(
    ty: &LayoutType,
    parameters: &BTreeSet<String>,
    layouts: &BTreeMap<String, FrontendTypeLayout>,
    where_: &str,
    errors: &mut Vec<String>,
) {
    match ty {
        LayoutType::Parameter(name) => {
            if !parameters.contains(name) {
                errors.push(format!(
                    "{}: parámetro genérico '{}' fuera de alcance",
                    where_, name
                ));
            }
        }
        LayoutType::View => {
            errors.push(format!(
                "{}: una vista no puede almacenarse en un layout propietario",
                where_
            ));
        }
        LayoutType::Named { name, args } => {
            if let Some(arity) = builtin_arity(name) {
                if args.len() != arity {
                    errors.push(format!(
                        "{}: '{}' requiere {} argumentos de tipo, recibió {}",
                        where_,
                        name,
                        arity,
                        args.len()
                    ));
                }
            } else if let Some(layout) = layouts.get(name) {
                if args.len() != layout.generic_params.len() {
                    errors.push(format!(
                        "{}: '{}' requiere {} argumentos genéricos, recibió {}",
                        where_,
                        name,
                        layout.generic_params.len(),
                        args.len()
                    ));
                }
            } else {
                errors.push(format!(
                    "{}: tipo '{}' no tiene layout declarado ni builtin conocido",
                    where_, name
                ));
            }
            for argument in args {
                validate_layout_type(argument, parameters, layouts, where_, errors);
            }
        }
        LayoutType::Unit
        | LayoutType::Bool
        | LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::I64
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64
        | LayoutType::F32
        | LayoutType::F64
        | LayoutType::Char
        | LayoutType::String => {}
    }
}

pub(super) fn layout_type_is_copy(
    ty: &LayoutType,
    parameters: &BTreeMap<&str, bool>,
    layouts: &BTreeMap<String, FrontendTypeLayout>,
) -> bool {
    match ty {
        LayoutType::Unit
        | LayoutType::Bool
        | LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::I64
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64
        | LayoutType::F32
        | LayoutType::F64
        | LayoutType::Char => true,
        LayoutType::Parameter(name) => parameters.get(name.as_str()).copied().unwrap_or(false),
        LayoutType::Named { name, args } if name == "Option" || name == "Result" => args
            .iter()
            .all(|arg| layout_type_is_copy(arg, parameters, layouts)),
        LayoutType::Named { name, args } => {
            let Some(layout) = layouts.get(name) else {
                return false;
            };
            if !layout.derives_copy {
                return false;
            }
            if args
                .iter()
                .any(|arg| !layout_type_is_copy(arg, parameters, layouts))
            {
                return false;
            }
            true
        }
        LayoutType::String | LayoutType::View => false,
    }
}

pub(super) fn verify_no_inline_recursion(layouts: &VerifiedTypeLayouts, errors: &mut Vec<String>) {
    fn visit(
        ty: &LayoutType,
        layouts: &VerifiedTypeLayouts,
        stack: &mut Vec<LayoutType>,
        depth: usize,
        errors: &mut Vec<String>,
    ) {
        if depth > 128 {
            errors.push(format!(
                "layout recursivo sin indirección supera el límite de expansión en {:?}",
                ty
            ));
            return;
        }
        match ty {
            LayoutType::Named { name, args: _ }
                if name == "Future" || name == "List" || name == "Map" =>
            {
                // Estos contenedores almacenan sus elementos fuera del layout
                // inline. La recursión de elementos se destruye en runtime.
            }
            LayoutType::Named { name, args } if name == "Option" || name == "Result" => {
                for argument in args {
                    visit(argument, layouts, stack, depth + 1, errors);
                }
            }
            LayoutType::Named { name, args } if builtin_arity(name).is_some() => {
                let _ = args;
            }
            LayoutType::Named { name, args } => {
                let key = LayoutType::Named {
                    name: name.clone(),
                    args: args.clone(),
                };
                if stack.contains(&key) {
                    errors.push(format!(
                        "layout con recursión por valor sin indirección: '{}'",
                        name
                    ));
                    return;
                }
                let Some(layout) = layouts.get(name) else {
                    return;
                };
                let substitutions = layout
                    .generic_params
                    .iter()
                    .zip(args.iter())
                    .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
                    .collect::<BTreeMap<_, _>>();
                stack.push(key);
                match &layout.kind {
                    FrontendTypeLayoutKind::Struct { fields } => {
                        for field in fields {
                            visit(
                                &substitute(&field.ty, &substitutions),
                                layouts,
                                stack,
                                depth + 1,
                                errors,
                            );
                        }
                    }
                    FrontendTypeLayoutKind::Enum { variants } => {
                        for variant in variants {
                            for field in &variant.fields {
                                visit(
                                    &substitute(&field.ty, &substitutions),
                                    layouts,
                                    stack,
                                    depth + 1,
                                    errors,
                                );
                            }
                        }
                    }
                    FrontendTypeLayoutKind::Opaque { .. } => {}
                }
                stack.pop();
            }
            LayoutType::Unit
            | LayoutType::Bool
            | LayoutType::I8
            | LayoutType::I16
            | LayoutType::I32
            | LayoutType::I64
            | LayoutType::U8
            | LayoutType::U16
            | LayoutType::U32
            | LayoutType::U64
            | LayoutType::F32
            | LayoutType::F64
            | LayoutType::Char
            | LayoutType::String
            | LayoutType::Parameter(_)
            | LayoutType::View => {}
        }
    }

    for layout in layouts.layouts.values() {
        let root = LayoutType::Named {
            name: layout.name.clone(),
            args: layout
                .generic_params
                .iter()
                .map(|parameter| LayoutType::Parameter(parameter.name.clone()))
                .collect(),
        };
        visit(&root, layouts, &mut Vec::new(), 0, errors);
    }
}

pub(crate) fn substitute(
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
                .map(|argument| substitute(argument, substitutions))
                .collect(),
        },
        _ => ty.clone(),
    }
}
