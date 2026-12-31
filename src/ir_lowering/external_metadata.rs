use super::{FrontendFunction, TypeFacts};

use crate::ast::{Item, Program, TypeRef};
use crate::typeck::Type as CheckedType;
use crate::verified_ir::{self, Type, ValueOwnership};

pub(super) fn collect_external_calls(program: &Program) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    for item in &program.items {
        let Item::Extern(external) = item else {
            continue;
        };
        for function in &external.functions {
            let receiver = function
                .params
                .iter()
                .find(|parameter| parameter.name == "self")
                .and_then(|parameter| parameter.ty.as_ref());
            let name = match receiver {
                Some(receiver) => format!("{}::{}", receiver.name, function.name),
                None => format!("{}::{}", external.module, function.name),
            };
            names.insert(name);
        }
    }
    names.into_iter().collect()
}

pub(super) fn collect_external_generics(
    program: &Program,
) -> Vec<verified_ir::FrontendExternalGeneric> {
    fn pattern_type(ty: &TypeRef, generic_params: &[String]) -> verified_ir::Type {
        use verified_ir::{Type, ValueOwnership};
        if generic_params.iter().any(|parameter| parameter == &ty.name) && ty.args.is_empty() {
            return Type::Unknown(ty.name.clone());
        }
        if ty.name == "str" {
            return Type::Ref {
                kind: verified_ir::BorrowKind::Shared,
                pointee: Box::new(Type::String),
            };
        }
        let args = ty
            .args
            .iter()
            .map(|argument| pattern_type(argument, generic_params))
            .collect::<Vec<_>>();
        match (ty.name.as_str(), args.as_slice()) {
            ("Unit", []) => Type::Unit,
            ("Bool", []) => Type::Bool,
            ("Int" | "Int64", []) => Type::I64,
            ("Float" | "Float64", []) => Type::F64,
            ("String", []) => Type::String,
            ("Error", []) => Type::Resource("Error".into()),
            _ => Type::Vega {
                head: ty.name.clone(),
                args,
                ownership: ValueOwnership::Owned,
            },
        }
    }
    let mut output = Vec::new();
    for item in &program.items {
        let Item::Extern(external) = item else {
            continue;
        };
        if external.abi != crate::ast::ExternAbi::C {
            continue;
        }
        for function in &external.functions {
            if function.generics.is_empty()
                || function
                    .params
                    .iter()
                    .any(|parameter| parameter.name == "self")
            {
                continue;
            }
            let generic_params = function
                .generics
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect::<Vec<_>>();
            let parameter_types = function
                .params
                .iter()
                .filter_map(|parameter| parameter.ty.as_ref())
                .map(|ty| pattern_type(ty, &generic_params))
                .collect();
            let return_type = function
                .ret
                .as_ref()
                .map(|ty| pattern_type(ty, &generic_params))
                .unwrap_or(verified_ir::Type::Unit);
            output.push(verified_ir::FrontendExternalGeneric {
                name: format!("{}::{}", external.module, function.name),
                generic_params,
                parameter_types,
                return_type,
            });
        }
    }
    output.sort_by(|left, right| left.name.cmp(&right.name));
    output
}

fn checked_conversion_type(ty: &CheckedType) -> Type {
    match ty {
        CheckedType::Con(name, args) => {
            let args = args.iter().map(checked_conversion_type).collect::<Vec<_>>();
            match (name.as_str(), args.as_slice()) {
                ("Unit", []) => Type::Unit,
                ("Bool", []) => Type::Bool,
                ("Int" | "Int64", []) => Type::I64,
                ("Float" | "Float64", []) => Type::F64,
                ("String", []) => Type::String,
                ("Error", []) => Type::Resource("Error".into()),
                _ => Type::Vega {
                    head: name.clone(),
                    args,
                    ownership: ValueOwnership::Owned,
                },
            }
        }
        CheckedType::Fn(params, result) => Type::Function {
            params: params.iter().map(checked_conversion_type).collect(),
            result: Box::new(checked_conversion_type(result)),
        },
        CheckedType::Never => Type::Unit,
        CheckedType::Var(index) => Type::Unknown(format!("tipo sin resolver {index}")),
        CheckedType::Dyn => Type::Unknown("dyn".into()),
    }
}

pub(super) fn collect_from_conversions(
    facts: &TypeFacts,
    functions: &[FrontendFunction],
) -> Result<Vec<verified_ir::FrontendFromConversion>, Vec<verified_ir::Diagnostic>> {
    let mut conversions = Vec::new();
    let mut diagnostics = Vec::new();
    for ((source_type, destination_type), function_name) in &facts.from_conversions {
        let Some(function) = functions
            .iter()
            .find(|function| &function.name == function_name)
        else {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: "typeck resolvió From a una función que no llegó a la IR".into(),
            });
            continue;
        };
        let Some(parameter) = function.params.first() else {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: "From verificado no tiene parámetro fuente".into(),
            });
            continue;
        };
        let Some(source) = function
            .locals
            .get(parameter.local.0 as usize)
            .filter(|local| local.id == parameter.local)
            .map(|local| local.ty.clone())
        else {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: "From verificado referencia un parámetro inexistente".into(),
            });
            continue;
        };
        let destination = function.return_type.clone();
        if function.params.len() != 1
            || source != checked_conversion_type(source_type)
            || destination != checked_conversion_type(destination_type)
            || !source.is_resource()
            || !destination.is_resource()
        {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: format!(
                    "firma From {:?} -> {:?} no coincide con {:?} -> {:?}",
                    source, destination, source_type, destination_type
                ),
            });
            continue;
        }
        conversions.push(verified_ir::FrontendFromConversion {
            source,
            destination,
            function: function_name.clone(),
            parameter_mode: parameter.mode,
        });
    }
    if diagnostics.is_empty() {
        conversions.sort_by(|left, right| {
            (&left.source, &left.destination, &left.function).cmp(&(
                &right.source,
                &right.destination,
                &right.function,
            ))
        });
        Ok(conversions)
    } else {
        Err(diagnostics)
    }
}
