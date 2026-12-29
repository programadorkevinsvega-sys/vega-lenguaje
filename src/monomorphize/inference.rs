use std::collections::{BTreeMap, BTreeSet};

use super::substitution::contains_unresolved;
use super::{ConcreteTypeArguments, TypeSubstitutions};
use crate::verified_ir::{FrontendFunction, Type};

pub(super) fn infer_substitution(
    template: &FrontendFunction,
    caller: &FrontendFunction,
    arguments: &[crate::verified_ir::ValueId],
    expected_types: &[Type],
    return_type: &Type,
) -> Result<(TypeSubstitutions, ConcreteTypeArguments), Vec<String>> {
    if arguments.len() != template.params.len() || expected_types.len() != arguments.len() {
        return Err(vec![format!(
            "llamada genérica a '{}' no coincide con la aridad de su plantilla",
            template.name
        )]);
    }

    let generic_names = template
        .generic_params
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut substitutions = BTreeMap::new();
    for (index, parameter) in template.params.iter().enumerate() {
        let Some(declaration) = template
            .locals
            .get(parameter.local.0 as usize)
            .filter(|local| local.id == parameter.local)
        else {
            return Err(vec![format!(
                "plantilla genérica '{}' referencia LocalId inválido",
                template.name
            )]);
        };
        let Some(argument) = caller
            .expressions
            .get(arguments[index].0 as usize)
            .filter(|expression| expression.id == arguments[index])
        else {
            return Err(vec![format!(
                "llamada a '{}' referencia ValueId de argumento inexistente",
                template.name
            )]);
        };
        let concrete = if expected_types[index] == Type::AnyRead {
            &argument.ty
        } else {
            &expected_types[index]
        };
        unify_type(
            &declaration.ty,
            concrete,
            &generic_names,
            &mut substitutions,
        )
        .map_err(|message| {
            vec![format!(
                "no se pudo especializar '{}', argumento {}: {}",
                template.name, index, message
            )]
        })?;
    }

    unify_type(
        &template.return_type,
        return_type,
        &generic_names,
        &mut substitutions,
    )
    .map_err(|message| {
        vec![format!(
            "no se pudo inferir el retorno genérico de '{}': {}",
            template.name, message
        )]
    })?;

    for generic in &template.generic_params {
        let Some(concrete) = substitutions.get(generic) else {
            return Err(vec![format!(
                "no se puede inferir el parámetro genérico '{}' de '{}'",
                generic, template.name
            )]);
        };
        if !concrete.is_known() || contains_unresolved(concrete) {
            return Err(vec![format!(
                "el parámetro '{}' de '{}' no tiene un tipo concreto: {:?}",
                generic, template.name, concrete
            )]);
        }
    }

    for (generic, bounds) in &template.generic_bounds {
        let Some(concrete) = substitutions.get(generic) else {
            continue;
        };
        for bound in bounds {
            if bound == "Copy" && !concrete.is_copy() {
                return Err(vec![format!(
                    "la especialización de '{}' viola el límite Copy para '{}': {:?}",
                    template.name, generic, concrete
                )]);
            }
        }
    }

    let concrete_arguments = template
        .generic_params
        .iter()
        .map(|generic| substitutions[generic].clone())
        .collect::<Vec<_>>();
    Ok((substitutions, concrete_arguments))
}

fn unify_type(
    pattern: &Type,
    concrete: &Type,
    generic_names: &BTreeSet<String>,
    substitutions: &mut BTreeMap<String, Type>,
) -> Result<(), String> {
    if let Type::Vega { head, args, .. } = pattern {
        if args.is_empty() && generic_names.contains(head) {
            if let Some(previous) = substitutions.get(head) {
                if previous != concrete {
                    return Err(format!(
                        "el tipo '{}' se infirió como {:?} y {:?}",
                        head, previous, concrete
                    ));
                }
            } else {
                substitutions.insert(head.clone(), concrete.clone());
            }
            return Ok(());
        }
    }

    match (pattern, concrete) {
        (
            Type::Vega {
                head: left,
                args: left_args,
                ..
            },
            Type::Vega {
                head: right,
                args: right_args,
                ..
            },
        ) if left == right && left_args.len() == right_args.len() => {
            for (left, right) in left_args.iter().zip(right_args) {
                unify_type(left, right, generic_names, substitutions)?;
            }
            Ok(())
        }
        (
            Type::Ref {
                kind: left_kind,
                pointee: left,
            },
            Type::Ref {
                kind: right_kind,
                pointee: right,
            },
        ) if left_kind == right_kind => unify_type(left, right, generic_names, substitutions),
        (
            Type::Function {
                params: left_params,
                result: left_result,
            },
            Type::Function {
                params: right_params,
                result: right_result,
            },
        ) if left_params.len() == right_params.len() => {
            for (left, right) in left_params.iter().zip(right_params) {
                unify_type(left, right, generic_names, substitutions)?;
            }
            unify_type(left_result, right_result, generic_names, substitutions)
        }
        _ if pattern == concrete => Ok(()),
        _ => Err(format!(
            "tipo esperado {:?}, recibido {:?}",
            pattern, concrete
        )),
    }
}
