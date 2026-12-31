use std::collections::HashMap;

use crate::ast::*;

use super::{is_rust_ident, is_supported_abi_type, rust_type, Generator};

pub(crate) fn generate(program: &Program) -> Result<String, String> {
    let mut externs = Vec::new();
    let mut main = None;

    for item in &program.items {
        match item {
            Item::Import(_) => {}
            Item::Extern(external) => {
                if external.abi != ExternAbi::Rust {
                    return Err(format!(
                        "el backend Rust nativo no puede tratar {} como Rust: el bloque declara ABI C",
                        external.module
                    ));
                }
                if external.module.split('.').any(|part| !is_rust_ident(part)) {
                    return Err(format!(
                        "la ruta del módulo Rust {} no es válida",
                        external.module
                    ));
                }
                for ty in &external.types {
                    if !ty.fields.is_empty() {
                        return Err(format!(
                            "el tipo externo Rust {}.{} debe ser opaco; no se importan campos ni layouts",
                            external.module, ty.name
                        ));
                    }
                }
                let opaque_types = external
                    .types
                    .iter()
                    .map(|ty| format!("{}.{}", external.module, ty.name))
                    .collect::<Vec<_>>();
                for external_type in &external.types {
                    if !is_rust_ident(&external_type.name) {
                        return Err(format!(
                            "el nombre de tipo Rust {}.{} no es un identificador válido",
                            external.module, external_type.name
                        ));
                    }
                }
                for function in &external.functions {
                    if function.is_async {
                        return Err(format!(
                            "la función Rust {}.{} es async; solo se admiten llamadas síncronas",
                            external.module, function.name
                        ));
                    }
                    if !function.generics.is_empty() {
                        return Err(format!(
                            "la función Rust {}.{} es genérica; falta especialización explícita",
                            external.module, function.name
                        ));
                    }
                    let return_type = function.ret.as_ref().ok_or_else(|| {
                        format!(
                            "la función Rust {}.{} debe declarar retorno",
                            external.module, function.name
                        )
                    })?;
                    if return_type.name == "str" {
                        let origin = function.from.as_deref().ok_or_else(|| {
                            format!(
                                "la función Rust {}.{} retorna str y debe declarar from",
                                external.module, function.name
                            )
                        })?;
                        let valid_origin = if origin == "self" {
                            function.params.first().is_some_and(|param| {
                                param.name == "self" && param.mode == Mode::Read
                            })
                        } else {
                            function.params.iter().any(|param| {
                                param.name == origin
                                    && param.mode == Mode::Read
                                    && param
                                        .ty
                                        .as_ref()
                                        .is_some_and(|ty| ty.name == "String" || ty.name == "str")
                            })
                        };
                        if !valid_origin {
                            return Err(format!(
                                "el origen from {} de {}.{} no es un préstamo read verificable",
                                origin, external.module, function.name
                            ));
                        }
                    } else if function.from.is_some() {
                        return Err(format!(
                            "{}::{} declara from pero no devuelve str",
                            external.module, function.name
                        ));
                    }
                    if !is_supported_abi_type(return_type, &opaque_types) {
                        return Err(format!(
                            "el retorno {} de {}.{} no pertenece al subconjunto Rust soportado (escalares, String, str, Result y handles opacos)",
                            return_type.name, external.module, function.name
                        ));
                    }
                    for param in &function.params {
                        let parameter_type = param.ty.as_ref().ok_or_else(|| {
                            format!(
                                "el parámetro Rust {}.{} debe tener tipo",
                                external.module, function.name
                            )
                        })?;
                        if !is_supported_abi_type(parameter_type, &opaque_types) {
                            return Err(format!(
                                "el parámetro {} de {}.{} usa el tipo {} fuera del subconjunto Rust soportado",
                                param.name, external.module, function.name, parameter_type.name
                            ));
                        }
                        if parameter_type.name == "str" && param.mode != Mode::Read {
                            return Err(format!(
                                "el parámetro str {}::{} solo admite read",
                                external.module, function.name
                            ));
                        }
                    }
                }
                externs.push(external);
            }
            Item::Fn(function) if function.name == "main" => {
                if main.is_some() {
                    return Err("hay más de una función main".to_string());
                }
                if !function.params.is_empty() || !function.generics.is_empty() {
                    return Err(
                        "main no admite parámetros ni genéricos en el backend Rust inicial"
                            .to_string(),
                    );
                }
                let result_main = function.ret.as_ref().is_some_and(|ret| {
                    ret.name == "Result"
                        && ret.args.len() == 2
                        && ret.args[0].name == "Unit"
                        && ret.args[0].args.is_empty()
                });
                let unit_main = function
                    .ret
                    .as_ref()
                    .is_none_or(|ret| ret.name == "Unit" && ret.args.is_empty());
                if !unit_main && !result_main {
                    return Err("main debe devolver Unit o Result[Unit, ErrorRust]".to_string());
                }
                main = Some(function);
            }
            Item::Fn(function) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera funciones Vega auxiliares: {}",
                    function.name
                ));
            }
            Item::Struct(structure) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera el struct Vega {}",
                    structure.name
                ));
            }
            Item::Enum(enumeration) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera el enum Vega {}",
                    enumeration.name
                ));
            }
            Item::Trait(trait_decl) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera el trait Vega {}",
                    trait_decl.name
                ));
            }
            Item::Impl(implementation) => {
                return Err(format!(
                    "el backend Rust inicial todavía no genera impl {}",
                    implementation.target.name
                ));
            }
        }
    }

    if externs.is_empty() {
        return Err("no hay un bloque extern Rust para seleccionar el backend nativo".to_string());
    }
    let main = main.ok_or_else(|| "no hay una función main".to_string())?;

    let all_opaque_types = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Extern(external) if external.abi == ExternAbi::Rust => Some(external),
            _ => None,
        })
        .flat_map(|external| {
            external
                .types
                .iter()
                .filter(|ty| ty.fields.is_empty())
                .map(move |ty| format!("{}.{}", external.module, ty.name))
        })
        .collect::<Vec<_>>();
    let main_returns_result = main.ret.as_ref().is_some_and(|ret| ret.name == "Result");
    let main_signature = if main_returns_result {
        format!(
            " -> {}",
            rust_type(main.ret.as_ref().expect("Result main"), &all_opaque_types)?
        )
    } else {
        String::new()
    };
    let mut generator = Generator {
        externs,
        scopes: vec![HashMap::new()],
        output: format!("// Generado por Vega: llamadas Rust nativas a las dependencias Cargo.\nfn main(){} {{\n", main_signature),
        indent: 1,
        main_returns_result,
    };
    let body = main
        .body
        .as_deref()
        .ok_or_else(|| "main no tiene cuerpo".to_string())?;
    generator.gen_block(body, false)?;
    generator.output.push_str("}\n");
    Ok(generator.output)
}
