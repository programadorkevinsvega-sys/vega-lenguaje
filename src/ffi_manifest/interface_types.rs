use crate::ast::{ExternDecl, Field, Item, Mode, Program, TypeRef};

use super::{ParameterDescriptor, ParameterMode};

pub(super) fn parameter_descriptor(
    parameter: &crate::ast::Param,
) -> Result<ParameterDescriptor, String> {
    let ty = parameter
        .ty
        .as_ref()
        .ok_or_else(|| format!("el parámetro externo {} no declara tipo", parameter.name))?;
    Ok(ParameterDescriptor {
        name: parameter.name.clone(),
        ty: type_ref_name(ty),
        mode: match parameter.mode {
            Mode::Read => ParameterMode::Read,
            Mode::Mut => ParameterMode::Mut,
            Mode::Own => ParameterMode::Own,
        },
    })
}

pub(super) fn type_ref_name(ty: &TypeRef) -> String {
    if ty.args.is_empty() {
        ty.name.clone()
    } else {
        let arguments = ty
            .args
            .iter()
            .map(type_ref_name)
            .collect::<Vec<_>>()
            .join(",");
        format!("{}[{}]", ty.name, arguments)
    }
}

fn c_ident(name: &str) -> String {
    let mut output = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_alphanumeric() || character == '_' {
            if index == 0 && character.is_ascii_digit() {
                output.push('_');
            }
            output.push(character);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "_".to_string()
    } else {
        output
    }
}

pub(super) fn ffi_symbol(module: &str, receiver: Option<&str>, name: &str) -> String {
    match receiver {
        Some(receiver) => {
            let simple = receiver.rsplit('.').next().unwrap_or(receiver);
            format!(
                "vega_{}_{}_{}",
                c_ident(module),
                c_ident(simple),
                c_ident(name)
            )
        }
        None => format!("vega_{}_{}", c_ident(module), c_ident(name)),
    }
}

pub(crate) fn ffi_drop_symbol(qualified_type: &str) -> String {
    let (module, name) = qualified_type
        .split_once('.')
        .unwrap_or(("", qualified_type));
    format!("vega_{}_{}_drop", c_ident(module), c_ident(name))
}

pub(super) fn type_has_resources(
    program: &Program,
    external: &ExternDecl,
    ty: &TypeRef,
    stack: &mut Vec<String>,
) -> Result<bool, String> {
    match (ty.name.as_str(), ty.args.len()) {
        ("Int" | "Float" | "Bool" | "Unit", 0) => Ok(false),
        ("String" | "str" | "Error", 0) => Ok(true),
        ("List", 1) | ("Map", 2) => Ok(true),
        ("Option", 1) => type_has_resources(program, external, &ty.args[0], stack),
        ("Result", 2) => Ok(type_has_resources(program, external, &ty.args[0], stack)?
            || type_has_resources(program, external, &ty.args[1], stack)?),
        (name, _) if ty.args.is_empty() => {
            let key = name.to_string();
            if stack.contains(&key) {
                return Err(format!(
                    "tipo recursivo no verificable en manifiesto FFI: {key}"
                ));
            }
            stack.push(key.clone());

            let external_type = external.types.iter().find(|candidate| {
                candidate.name == name || format!("{}.{}", external.module, candidate.name) == name
            });
            let result = if let Some(external_type) = external_type {
                if external_type.fields.is_empty() {
                    Ok(true)
                } else {
                    fields_have_resources(program, external, &external_type.fields, stack)
                }
            } else if let Some(structure) = program.items.iter().find_map(|item| match item {
                Item::Struct(structure) if structure.name == name => Some(structure),
                _ => None,
            }) {
                fields_have_resources(program, external, &structure.fields, stack)
            } else if let Some(enumeration) = program.items.iter().find_map(|item| match item {
                Item::Enum(enumeration) if enumeration.name == name => Some(enumeration),
                _ => None,
            }) {
                let mut owned = false;
                for variant in &enumeration.variants {
                    for field in &variant.fields {
                        if type_has_resources(program, external, &field.ty, stack)? {
                            owned = true;
                            break;
                        }
                    }
                    if owned {
                        break;
                    }
                }
                Ok(owned)
            } else {
                Err(format!(
                    "tipo {name} no se puede resolver al derivar ownership del manifiesto FFI"
                ))
            };
            stack.pop();
            result
        }
        _ => Err(format!(
            "tipo genérico o aridad no soportada en contrato FFI: {}",
            type_ref_name(ty)
        )),
    }
}

fn fields_have_resources(
    program: &Program,
    external: &ExternDecl,
    fields: &[Field],
    stack: &mut Vec<String>,
) -> Result<bool, String> {
    for field in fields {
        if type_has_resources(program, external, &field.ty, stack)? {
            return Ok(true);
        }
    }
    Ok(false)
}
