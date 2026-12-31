use super::{is_nominal_owned_type, type_mangle, Error, HashMap, Type};
pub(super) fn err(function: &str, message: impl Into<String>) -> Error {
    Error {
        function: function.into(),
        message: message.into(),
    }
}

pub(super) fn ident(value: &str) -> String {
    let mut output = String::new();
    for (index, ch) in value.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if index == 0 && ch.is_ascii_digit() {
                output.push('_');
            }
            output.push(ch);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "_vega".into()
    } else {
        output
    }
}

pub(super) fn external_symbol(name: &str) -> String {
    let normalized = name.replace("::", "_").replace('.', "_");
    format!("vega_{}", ident(&normalized))
}

pub(super) fn external_method_name(
    external_calls: &[String],
    receiver: &Type,
    method: &str,
) -> Option<String> {
    let type_name = match receiver {
        Type::Resource(type_name) => type_name,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if is_nominal_owned_type(receiver) => head,
        _ => return None,
    };
    let expected = format!("{type_name}::{method}");
    external_calls
        .iter()
        .find(|name| **name == expected)
        .cloned()
}

pub(super) fn unify_external_type(
    pattern: &Type,
    actual: &Type,
    generic_params: &[String],
    substitutions: &mut HashMap<String, Type>,
) -> bool {
    match pattern {
        Type::Unknown(name) if generic_params.iter().any(|generic| generic == name) => {
            if matches!(actual, Type::Unknown(_) | Type::AnyRead) {
                return false;
            }
            match substitutions.get(name) {
                Some(previous) => previous == actual,
                None => {
                    substitutions.insert(name.clone(), actual.clone());
                    true
                }
            }
        }
        Type::Vega {
            head: expected_head,
            args: expected_args,
            ..
        } => match actual {
            Type::Vega { head, args, .. }
                if head == expected_head && args.len() == expected_args.len() =>
            {
                expected_args.iter().zip(args).all(|(pattern, actual)| {
                    unify_external_type(pattern, actual, generic_params, substitutions)
                })
            }
            _ => false,
        },
        Type::Ref {
            kind: expected_kind,
            pointee,
        } => {
            matches!(actual, Type::Ref { kind, pointee: actual } if kind == expected_kind && unify_external_type(pointee, actual, generic_params, substitutions))
        }
        _ => pattern == actual,
    }
}

pub(super) fn external_generic_symbol(
    declarations: &[crate::resource_ir::ResourceExternalGeneric],
    name: &str,
    arguments: &[Type],
    return_type: &Type,
) -> Option<String> {
    let declaration = declarations
        .iter()
        .find(|declaration| declaration.name == name)?;
    if declaration.parameter_types.len() != arguments.len() {
        return None;
    }
    let mut substitutions = HashMap::new();
    if !declaration
        .parameter_types
        .iter()
        .zip(arguments)
        .all(|(pattern, actual)| {
            unify_external_type(
                pattern,
                actual,
                &declaration.generic_params,
                &mut substitutions,
            )
        })
        || !unify_external_type(
            &declaration.return_type,
            return_type,
            &declaration.generic_params,
            &mut substitutions,
        )
    {
        return None;
    }
    let suffix = declaration
        .generic_params
        .iter()
        .map(|generic| type_mangle(substitutions.get(generic)?))
        .collect::<Option<Vec<_>>>()?
        .join("_");
    Some(format!("{}__{}", external_symbol(name), suffix))
}

pub(super) fn c_bytes(bytes: &[u8]) -> String {
    let mut output = String::from("\"");
    for byte in bytes {
        output.push_str(&format!("\\{:03o}", byte));
    }
    output.push('"');
    output
}

pub(super) fn owner_kind(kind: crate::owner_model::OwnerIdentityKind) -> u32 {
    match kind {
        crate::owner_model::OwnerIdentityKind::Parameter => 0,
        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
        crate::owner_model::OwnerIdentityKind::Projection => 2,
        crate::owner_model::OwnerIdentityKind::Phi => 3,
        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
    }
}
