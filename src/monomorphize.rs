//! Concrete specialization of generic frontend functions.
//!
//! The type checker validates generic calls first. This pass then uses those
//! checked argument/return types to clone a template with concrete types,
//! rewrites call targets, and leaves only executable instances for ownership
//! CFG construction and Drop/layout verification.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::verified_ir::{FrontendCallable, FrontendExpressionKind, FrontendFunction, Type};

type TypeSubstitutions = BTreeMap<String, Type>;
type ConcreteTypeArguments = Vec<Type>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecializationInfo {
    pub function: String,
    pub type_args: Vec<Type>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecializationOutput {
    pub functions: Vec<FrontendFunction>,
    pub instances: Vec<SpecializationInfo>,
}

#[cfg(test)]
fn specialize_functions(
    functions: Vec<FrontendFunction>,
) -> Result<Vec<FrontendFunction>, Vec<String>> {
    Ok(specialize_functions_with_metadata(functions)?.functions)
}

pub fn specialize_functions_with_metadata(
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

fn infer_substitution(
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

fn specialize_template(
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

fn contains_unresolved(ty: &Type) -> bool {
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

fn specialization_name(function: &str, arguments: &[Type]) -> Result<String, Vec<String>> {
    let suffixes = arguments
        .iter()
        .map(mangle_concrete_type)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("{}__{}", function, suffixes.join("_")))
}

/// Materializes the runtime monomorphization records from concrete frontend
/// functions, verified physical layouts, and the exact Drop plans those
/// functions require.
pub fn build_runtime_instances(
    specializations: &[SpecializationInfo],
    module: &crate::verified_ir::FrontendModule,
    drop_plans: &BTreeMap<crate::verified_ir::LayoutType, crate::drop_glue::DropGluePlan>,
    target: &crate::drop_glue::TargetDataLayout,
) -> Result<Vec<crate::runtime_semantics::MonomorphizedInstance>, Vec<String>> {
    let verified_layouts = crate::drop_glue::verify_type_layouts(&module.layouts)?;
    target.verify().map_err(|error| vec![error])?;
    let mut instances = Vec::new();
    let mut errors = Vec::new();

    for specialization in specializations {
        let Some(function) = module
            .functions
            .iter()
            .find(|function| function.name == specialization.function)
        else {
            errors.push(format!(
                "la especialización '{}' no existe en el frontend concreto",
                specialization.function
            ));
            continue;
        };
        if !function.generic_params.is_empty() {
            errors.push(format!(
                "la función '{}' conserva parámetros genéricos tras especializar",
                function.name
            ));
            continue;
        }

        let type_args = match specialization
            .type_args
            .iter()
            .map(runtime_concrete_type)
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(args) => args,
            Err(error) => {
                errors.push(format!("instancia '{}': {error}", function.name));
                continue;
            }
        };

        let mut roots = BTreeSet::new();
        let types = std::iter::once(&function.return_type)
            .chain(function.locals.iter().map(|local| &local.ty))
            .chain(function.expressions.iter().map(|expression| &expression.ty));
        for ty in types {
            match crate::drop_glue::layout_type_from_ir_type(ty) {
                Ok(crate::verified_ir::LayoutType::View) => {}
                Ok(root) => {
                    roots.insert(root);
                }
                Err(message) => errors.push(format!(
                    "layout de '{}' no materializable para fingerprint: {}",
                    function.name, message
                )),
            }
        }

        let mut computed_layouts = Vec::new();
        let mut delegated_layouts = Vec::new();
        for root in &roots {
            if crate::drop_glue::layout_contains_rust_native_abi(&verified_layouts, root) {
                delegated_layouts.push((root.clone(), "rust-native".to_string()));
            } else if crate::drop_glue::layout_contains_deferred_async(&verified_layouts, root) {
                delegated_layouts.push((root.clone(), "async-state-machine".to_string()));
            } else {
                match crate::drop_glue::compute_type_layout(&verified_layouts, root, target) {
                    Ok(layout) => computed_layouts.push(layout),
                    Err(error) => errors.push(format!(
                        "fingerprint de layout de '{}' para {:?}: {}",
                        function.name, root, error
                    )),
                }
            }
        }

        let mut function_drop_plans = Vec::new();
        let owned_types = std::iter::once(&function.return_type)
            .chain(function.locals.iter().map(|local| &local.ty))
            .chain(function.expressions.iter().map(|expression| &expression.ty))
            .filter(|ty| ty.is_resource());
        for ty in owned_types {
            match crate::drop_glue::layout_type_from_ir_type(ty) {
                Ok(root) => {
                    if let Some(plan) = drop_plans.get(&root) {
                        // Aggregate layout-only plans exist for concrete
                        // structs whose fields have no destructor. They are
                        // useful to backend layout consumers, but must not be
                        // included in the monomorphized Drop fingerprint.
                        match crate::drop_glue::DropGluePlan::build(&verified_layouts, root.clone())
                        {
                            Ok(Some(_)) => function_drop_plans.push((root, plan.clone())),
                            Ok(None) => {}
                            Err(plan_errors) => errors.extend(plan_errors),
                        }
                    } else {
                        match crate::drop_glue::DropGluePlan::build(&verified_layouts, root.clone()) {
                            Ok(None) => {}
                            Ok(Some(_)) => errors.push(format!(
                                "la instancia '{}' requiere DropGluePlan para {:?}, pero no fue conectado al módulo",
                                function.name, root
                            )),
                            Err(plan_errors) => errors.extend(plan_errors),
                        }
                    }
                }
                Err(message) => errors.push(format!(
                    "Drop fingerprint de '{}': {}",
                    function.name, message
                )),
            }
        }
        function_drop_plans.sort_by(|left, right| left.0.cmp(&right.0));
        function_drop_plans.dedup_by(|left, right| left.0 == right.0);

        let layout_fingerprint = stable_fingerprint(&(
            &function.name,
            &type_args,
            &computed_layouts,
            &delegated_layouts,
        ));
        let drop_fingerprint = if function_drop_plans.is_empty() {
            None
        } else {
            Some(stable_fingerprint(&function_drop_plans))
        };

        let instance = crate::runtime_semantics::MonomorphizedInstance {
            function: function.name.clone(),
            type_args,
            layout_fingerprint,
            drop_fingerprint,
        };
        if let Err(instance_errors) = instance.verify() {
            errors.extend(instance_errors);
        } else {
            instances.push(instance);
        }
    }

    if errors.is_empty() {
        Ok(instances)
    } else {
        errors.sort();
        errors.dedup();
        Err(errors)
    }
}

fn runtime_concrete_type(ty: &Type) -> Result<crate::runtime_semantics::ConcreteType, String> {
    use crate::runtime_semantics::ConcreteType;
    use crate::verified_ir::BorrowKind;

    match ty {
        Type::Unit => Ok(ConcreteType::Unit),
        Type::Bool => Ok(ConcreteType::Bool),
        Type::I64 => Ok(ConcreteType::I64),
        Type::F64 => Ok(ConcreteType::F64),
        Type::String => Ok(ConcreteType::String),
        Type::Resource(path) => Ok(ConcreteType::Named {
            path: path.clone(),
            args: Vec::new(),
        }),
        Type::Vega { head, args, .. } => Ok(ConcreteType::Named {
            path: head.clone(),
            args: args
                .iter()
                .map(runtime_concrete_type)
                .collect::<Result<Vec<_>, _>>()?,
        }),
        Type::Ref { kind, pointee } => Ok(ConcreteType::Ref {
            mutable: *kind == BorrowKind::Mutable,
            pointee: Box::new(runtime_concrete_type(pointee)?),
        }),
        Type::Function { .. } => Err(format!(
            "tipo función {:?} todavía no tiene identidad de layout monomorfizado",
            ty
        )),
        Type::Unknown(name) => Err(format!("tipo desconocido '{}' en instancia concreta", name)),
        Type::AnyRead => Err("AnyRead no puede ser argumento genérico concreto".into()),
    }
}

fn stable_fingerprint<T: std::fmt::Debug>(value: &T) -> String {
    let encoded = format!("{value:?}");
    let mut hash = 0xcbf29ce484222325u64;
    for byte in encoded.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("vega-fnv1a64-{hash:016x}")
}

fn mangle_concrete_type(ty: &Type) -> Result<String, Vec<String>> {
    let clean = |name: &str| {
        name.chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };
    match ty {
        Type::Unit => Ok("Unit".into()),
        Type::Bool => Ok("Bool".into()),
        Type::I64 => Ok("Int".into()),
        Type::F64 => Ok("Float".into()),
        Type::String => Ok("Str".into()),
        Type::Resource(name) => Ok(clean(name)),
        Type::Vega { head, args, .. } => {
            let head = clean(head);
            if args.is_empty() {
                Ok(head)
            } else {
                let args = args
                    .iter()
                    .map(mangle_concrete_type)
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("{}_{}", head, args.join("_")))
            }
        }
        Type::Ref { kind, pointee } => {
            Ok(format!("Ref_{:?}_{}", kind, mangle_concrete_type(pointee)?))
        }
        Type::Function { .. } | Type::Unknown(_) | Type::AnyRead => Err(vec![format!(
            "el tipo {:?} no puede formar parte de un nombre de especialización",
            ty
        )]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verified_ir::{
        FrontendAccess, FrontendExpression, FrontendLocal, FrontendParameter,
        FrontendStatementKind, LocalId, ParamMode, ValueId, ValueOwnership,
    };

    fn local(id: u32, name: &str, ty: Type, mode: Option<ParamMode>) -> FrontendLocal {
        FrontendLocal {
            id: LocalId(id),
            name: name.into(),
            ty,
            mutable: false,
            parameter: mode,
        }
    }

    #[test]
    fn specializes_generic_function_for_distinct_concrete_types() {
        let mut template = FrontendFunction {
            name: "identity".into(),
            params: vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            generic_params: vec!["T".into()],
            generic_bounds: vec![("T".into(), vec![])],
            attributes: vec![],
            is_async: false,
            return_type: Type::Vega {
                head: "T".into(),
                args: vec![],
                ownership: ValueOwnership::Owned,
            },
            return_origin: None,
            locals: vec![local(
                0,
                "value",
                Type::Vega {
                    head: "T".into(),
                    args: vec![],
                    ownership: ValueOwnership::Owned,
                },
                Some(ParamMode::Own),
            )],
            expressions: vec![FrontendExpression {
                id: ValueId(0),
                ty: Type::Vega {
                    head: "T".into(),
                    args: vec![],
                    ownership: ValueOwnership::Owned,
                },
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            }],
            temporary_values: vec![],
            body: vec![crate::verified_ir::FrontendStatement {
                kind: FrontendStatementKind::Return(Some(ValueId(0))),
            }],
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        };
        let call = |value_id: u32, ty: Type| FrontendExpression {
            id: ValueId(value_id),
            ty: ty.clone(),
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Call {
                callee: FrontendCallable::Named("identity".into()),
                arguments: vec![ValueId(value_id - 1)],
                argument_modes: vec![ParamMode::Own],
                expected_argument_types: vec![ty],
                receiver_mode: None,
            },
        };
        let mut caller = FrontendFunction {
            name: "main".into(),
            params: vec![],
            generic_params: vec![],
            generic_bounds: vec![],
            attributes: vec![],
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![
                local(0, "number", Type::I64, None),
                local(1, "text", Type::String, None),
            ],
            expressions: vec![
                FrontendExpression {
                    id: ValueId(0),
                    ty: Type::I64,
                    access: FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(0)),
                },
                call(1, Type::I64),
                FrontendExpression {
                    id: ValueId(2),
                    ty: Type::String,
                    access: FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(1)),
                },
                call(3, Type::String),
            ],
            temporary_values: vec![],
            body: vec![],
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        };

        // Fix IDs in the template/caller expressions are dense by construction.
        template.expressions[0].id = ValueId(0);
        let specialized = specialize_functions(vec![template, caller.clone()]).unwrap();
        assert_eq!(specialized.len(), 3);
        assert!(specialized
            .iter()
            .any(|function| function.name == "identity__Int"
                && function.return_type == Type::I64
                && function.generic_params.is_empty()));
        assert!(specialized
            .iter()
            .any(|function| function.name == "identity__Str"
                && function.return_type == Type::String
                && function.generic_params.is_empty()));
        caller = specialized
            .iter()
            .find(|function| function.name == "main")
            .unwrap()
            .clone();
        assert!(matches!(
            &caller.expressions[1].kind,
            FrontendExpressionKind::Call { callee: FrontendCallable::Named(name), .. }
                if name == "identity__Int"
        ));
        assert!(matches!(
            &caller.expressions[3].kind,
            FrontendExpressionKind::Call { callee: FrontendCallable::Named(name), .. }
                if name == "identity__Str"
        ));
    }

    #[test]
    fn rejects_copy_bound_violation_at_specialization() {
        let template = FrontendFunction {
            name: "copy_only".into(),
            params: vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Read,
            }],
            generic_params: vec!["T".into()],
            generic_bounds: vec![("T".into(), vec!["Copy".into()])],
            attributes: vec![],
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![local(
                0,
                "value",
                Type::Vega {
                    head: "T".into(),
                    args: vec![],
                    ownership: ValueOwnership::Copy,
                },
                Some(ParamMode::Read),
            )],
            expressions: vec![],
            temporary_values: vec![],
            body: vec![],
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        };
        let caller = FrontendFunction {
            name: "main".into(),
            params: vec![],
            generic_params: vec![],
            generic_bounds: vec![],
            attributes: vec![],
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![local(0, "text", Type::String, None)],
            expressions: vec![
                FrontendExpression {
                    id: ValueId(0),
                    ty: Type::String,
                    access: FrontendAccess::Read,
                    kind: FrontendExpressionKind::Local(LocalId(0)),
                },
                FrontendExpression {
                    id: ValueId(1),
                    ty: Type::Unit,
                    access: FrontendAccess::Read,
                    kind: FrontendExpressionKind::Call {
                        callee: FrontendCallable::Named("copy_only".into()),
                        arguments: vec![ValueId(0)],
                        argument_modes: vec![ParamMode::Read],
                        expected_argument_types: vec![Type::String],
                        receiver_mode: None,
                    },
                },
            ],
            temporary_values: vec![],
            body: vec![],
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        };
        assert!(specialize_functions(vec![template, caller]).unwrap_err()[0].contains("Copy"));
    }
}
