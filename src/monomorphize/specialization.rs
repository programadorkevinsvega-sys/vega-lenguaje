use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::*;
use crate::verified_ir::{FrontendCallable, FrontendExpressionKind};

#[cfg(test)]
pub(super) fn specialize_functions(
    functions: Vec<FrontendFunction>,
) -> Result<Vec<FrontendFunction>, Vec<String>> {
    Ok(specialize_functions_with_metadata(functions)?.functions)
}

pub(crate) fn specialize_functions_with_metadata(
    functions: Vec<FrontendFunction>,
) -> Result<SpecializationOutput, Vec<String>> {
    let mut templates = BTreeMap::new();
    let mut output = Vec::new();
    let mut output_names = BTreeSet::new();
    let mut errors = Vec::new();

    for function in functions {
        if function.generic_params.is_empty() {
            if !output_names.insert(function.name.clone()) {
                errors.push(format!("función frontend duplicada '{}'", function.name));
            }
            output.push(function);
        } else if templates.insert(function.name.clone(), function).is_some() {
            errors.push("hay más de una plantilla genérica con el mismo nombre".into());
        }
    }
    if !errors.is_empty() {
        errors.sort();
        errors.dedup();
        return Err(errors);
    }

    let mut pending_callers = (0..output.len()).collect::<VecDeque<_>>();
    let mut specializations = BTreeMap::<(String, Vec<Type>), usize>::new();
    let mut instances = Vec::new();

    while let Some(caller_index) = pending_callers.pop_front() {
        let expression_count = output[caller_index].expressions.len();
        for expression_index in 0..expression_count {
            let call = {
                let caller = &output[caller_index];
                let expression = &caller.expressions[expression_index];
                match &expression.kind {
                    FrontendExpressionKind::Call {
                        callee: FrontendCallable::Named(name),
                        arguments,
                        expected_argument_types,
                        ..
                    } if templates.contains_key(name) => Some((
                        name.clone(),
                        arguments.clone(),
                        expected_argument_types.clone(),
                        expression.ty.clone(),
                    )),
                    _ => None,
                }
            };
            let Some((template_name, arguments, expected_types, return_type)) = call else {
                continue;
            };
            let template = templates
                .get(&template_name)
                .expect("template was checked above");
            let caller = &output[caller_index];
            let (substitutions, concrete_arguments) =
                infer_substitution(template, caller, &arguments, &expected_types, &return_type)?;

            let key = (template_name.clone(), concrete_arguments.clone());
            let specialized_name = if let Some(index) = specializations.get(&key) {
                output[*index].name.clone()
            } else {
                let name = specialization_name(&template_name, &concrete_arguments)?;
                if output_names.contains(&name) {
                    return Err(vec![format!(
                        "la especialización '{}' colisiona con una función existente",
                        name
                    )]);
                }
                let specialized = specialize_template(
                    template,
                    &name,
                    &substitutions,
                    &template.generic_params.iter().cloned().collect(),
                )?;
                instances.push(SpecializationInfo {
                    function: name.clone(),
                    type_args: concrete_arguments.clone(),
                });
                let index = output.len();
                output_names.insert(name.clone());
                output.push(specialized);
                specializations.insert(key, index);
                pending_callers.push_back(index);
                name
            };

            let expression = &mut output[caller_index].expressions[expression_index];
            let FrontendExpressionKind::Call { callee, .. } = &mut expression.kind else {
                unreachable!("el índice se obtuvo de FrontendExpressionKind::Call");
            };
            *callee = FrontendCallable::Named(specialized_name);
        }
    }

    Ok(SpecializationOutput {
        functions: output,
        instances,
    })
}
