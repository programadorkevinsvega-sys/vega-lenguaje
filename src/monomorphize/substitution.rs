use std::collections::BTreeSet;

use super::type_helpers::mangle_concrete_type;
use super::TypeSubstitutions;
use crate::verified_ir::{FrontendExpressionKind, FrontendFunction, Type};

pub(super) fn specialize_template(
    template: &FrontendFunction,
    name: &str,
    substitutions: &TypeSubstitutions,
    generic_parameters: &BTreeSet<String>,
) -> Result<FrontendFunction, Vec<String>> {
    let mut function = template.clone();
    function.name = name.to_string();
    function.generic_params.clear();
    function.generic_bounds.clear();
    function.return_type = substitute_type(&function.return_type, substitutions)?;
    for local in &mut function.locals {
        local.ty = substitute_type(&local.ty, substitutions)?;
    }
    for expression in &mut function.expressions {
        expression.ty = substitute_type(&expression.ty, substitutions)?;
        if let FrontendExpressionKind::Call {
            expected_argument_types,
            ..
        } = &mut expression.kind
        {
            for expected in expected_argument_types {
                *expected = substitute_type(expected, substitutions)?;
            }
        }
    }

    if contains_unresolved(&function.return_type)
        || contains_generic_parameter(&function.return_type, generic_parameters)
    {
        return Err(vec![format!(
            "la especialización '{}' dejó sin resolver su tipo de retorno: {:?}",
            name, function.return_type
        )]);
    }
    for local in &function.locals {
        if contains_unresolved(&local.ty)
            || contains_generic_parameter(&local.ty, generic_parameters)
        {
            return Err(vec![format!(
                "la especialización '{}' dejó sin resolver el tipo del local '{}': {:?}",
                name, local.name, local.ty
            )]);
        }
    }
    for expression in &function.expressions {
        if contains_unresolved(&expression.ty)
            || contains_generic_parameter(&expression.ty, generic_parameters)
        {
            return Err(vec![format!(
                "la especialización '{}' dejó sin resolver ValueId {}: {:?}",
                name, expression.id.0, expression.ty
            )]);
        }
    }
    Ok(function)
}

fn substitute_type(ty: &Type, substitutions: &TypeSubstitutions) -> Result<Type, Vec<String>> {
    match ty {
        Type::Vega { head, args, .. } if args.is_empty() && substitutions.contains_key(head) => {
            Ok(substitutions[head].clone())
        }
        Type::Vega {
            head,
            args,
            ownership,
        } => Ok(Type::Vega {
            head: head.clone(),
            args: args
                .iter()
                .map(|argument| substitute_type(argument, substitutions))
                .collect::<Result<Vec<_>, _>>()?,
            ownership: *ownership,
        }),
        Type::Function { params, result } => Ok(Type::Function {
            params: params
                .iter()
                .map(|parameter| substitute_type(parameter, substitutions))
                .collect::<Result<Vec<_>, _>>()?,
            result: Box::new(substitute_type(result, substitutions)?),
        }),
        Type::Ref { kind, pointee } => Ok(Type::Ref {
            kind: *kind,
            pointee: Box::new(substitute_type(pointee, substitutions)?),
        }),
        other => Ok(other.clone()),
    }
}

pub(super) fn contains_unresolved(ty: &Type) -> bool {
    match ty {
        Type::Unknown(_) | Type::AnyRead => true,
        Type::Vega { args, .. } => args.iter().any(contains_unresolved),
        Type::Function { params, result } => {
            params.iter().any(contains_unresolved) || contains_unresolved(result)
        }
        Type::Ref { pointee, .. } => contains_unresolved(pointee),
        _ => false,
    }
}

fn contains_generic_parameter(ty: &Type, parameters: &BTreeSet<String>) -> bool {
    match ty {
        Type::Vega { head, args, .. } => {
            (args.is_empty() && parameters.contains(head))
                || args
                    .iter()
                    .any(|argument| contains_generic_parameter(argument, parameters))
        }
        Type::Function { params, result } => {
            params
                .iter()
                .any(|parameter| contains_generic_parameter(parameter, parameters))
                || contains_generic_parameter(result, parameters)
        }
        Type::Ref { pointee, .. } => contains_generic_parameter(pointee, parameters),
        _ => false,
    }
}

pub(super) fn specialization_name(
    function: &str,
    arguments: &[Type],
) -> Result<String, Vec<String>> {
    let suffixes = arguments
        .iter()
        .map(mangle_concrete_type)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("{}__{}", function, suffixes.join("_")))
}
