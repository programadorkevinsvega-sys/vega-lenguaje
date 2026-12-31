use crate::ast::{ExternAbi, ExternDecl, Item, Program};

use super::interface_types::{
    ffi_drop_symbol, ffi_symbol, parameter_descriptor, type_has_resources, type_ref_name,
};
use super::interface_validation::validate_interface;
use super::{
    FieldDescriptor, InterfaceDescriptor, ParameterDescriptor, ParameterMode, ResourceOwnership,
    ReturnOwnership, SymbolDescriptor, SymbolKind, TypeDescriptor, TypeRepresentation,
};

/// Deriva la interfaz C verificable a partir del AST, sin duplicar firmas en
/// un segundo archivo JSON. La biblioteca se asocia a un único módulo extern.
pub(crate) fn interface_from_program(
    program: &Program,
    module: &str,
) -> Result<InterfaceDescriptor, String> {
    let externs: Vec<&ExternDecl> = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Extern(ex) if ex.module == module => Some(ex),
            _ => None,
        })
        .collect();
    if externs.len() != 1 {
        return Err(format!(
            "el programa debe contener exactamente un bloque extern para el módulo {module}; encontrados {}",
            externs.len()
        ));
    }
    if !program
        .items
        .iter()
        .any(|item| matches!(item, Item::Import(path) if path.join(".") == module))
    {
        return Err(format!(
            "el programa declara extern {module}, pero no contiene import {module}"
        ));
    }
    let external = externs[0];
    if external.abi != ExternAbi::C {
        return Err(format!(
            "el manifiesto C v2 no puede sellar el módulo {module}: su bloque extern selecciona ABI Rust"
        ));
    }
    let mut symbols = Vec::new();
    let mut types = Vec::new();

    for external_type in &external.types {
        let full_name = format!("{module}.{}", external_type.name);
        if external_type.fields.is_empty() {
            let destructor = ffi_drop_symbol(&full_name);
            types.push(TypeDescriptor {
                name: full_name.clone(),
                representation: TypeRepresentation::Opaque,
                ownership: ResourceOwnership::Owned,
                destructor: Some(destructor.clone()),
                fields: Vec::new(),
            });
            symbols.push(SymbolDescriptor {
                name: destructor,
                kind: SymbolKind::Destructor,
                receiver: Some(ParameterDescriptor {
                    name: "self".into(),
                    ty: full_name,
                    mode: ParameterMode::Own,
                }),
                parameters: Vec::new(),
                return_type: None,
                return_ownership: ReturnOwnership::Trivial,
            });
        } else {
            let mut fields = Vec::new();
            for field in &external_type.fields {
                fields.push(FieldDescriptor {
                    name: field.name.clone(),
                    ty: type_ref_name(&field.ty),
                });
            }
            let ownership = if external_type
                .fields
                .iter()
                .try_fold(false, |owned, field| {
                    if owned {
                        Ok(true)
                    } else {
                        type_has_resources(program, external, &field.ty, &mut Vec::new())
                    }
                })? {
                ResourceOwnership::Owned
            } else {
                ResourceOwnership::Trivial
            };
            types.push(TypeDescriptor {
                name: full_name,
                representation: TypeRepresentation::Record,
                ownership,
                destructor: None,
                fields,
            });
        }
    }

    for function in &external.functions {
        if function.is_async {
            return Err(format!(
                "no se puede verificar el manifiesto C de {module}: {} es async y el ABI C v2 es síncrono",
                function.name
            ));
        }
        if !function.generics.is_empty() {
            return Err(format!(
                "no se puede derivar todavía una interfaz C estable para la función genérica {module}.{}; sus símbolos dependen de las especializaciones concretas",
                function.name
            ));
        }
        let receiver = function
            .params
            .iter()
            .find(|parameter| parameter.name == "self");
        let receiver_descriptor = match receiver {
            Some(parameter) => Some(parameter_descriptor(parameter)?),
            None => None,
        };
        let mut parameters = Vec::new();
        for parameter in function
            .params
            .iter()
            .filter(|parameter| parameter.name != "self")
        {
            parameters.push(parameter_descriptor(parameter)?);
        }
        let receiver_type = receiver.and_then(|parameter| parameter.ty.as_ref());
        let symbol = ffi_symbol(
            module,
            receiver_type.map(|ty| ty.name.as_str()),
            &function.name,
        );
        let return_type = function.ret.as_ref().ok_or_else(|| {
            format!(
                "la función externa {}.{} no declara retorno",
                module, function.name
            )
        })?;
        let return_ownership = if function.from.is_some() {
            let from = function.from.as_deref().unwrap_or_default();
            if !function
                .params
                .iter()
                .any(|parameter| parameter.name == from)
            {
                return Err(format!(
                    "el retorno prestado de {}.{} depende del parámetro inexistente {from}",
                    module, function.name
                ));
            }
            ReturnOwnership::Borrowed
        } else if type_has_resources(program, external, return_type, &mut Vec::new())? {
            ReturnOwnership::Owned
        } else {
            ReturnOwnership::Trivial
        };
        symbols.push(SymbolDescriptor {
            name: symbol,
            kind: if receiver_descriptor.is_some() {
                SymbolKind::Method
            } else {
                SymbolKind::Function
            },
            receiver: receiver_descriptor,
            parameters,
            return_type: Some(type_ref_name(return_type)),
            return_ownership,
        });
    }

    symbols.sort_by(|left, right| left.name.cmp(&right.name));
    types.sort_by(|left, right| left.name.cmp(&right.name));
    let interface = InterfaceDescriptor { symbols, types };
    validate_interface(&interface)?;
    Ok(interface)
}
