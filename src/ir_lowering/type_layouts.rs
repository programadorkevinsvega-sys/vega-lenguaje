use super::derives_copy;
use std::collections::HashSet;

use crate::ast;
use crate::ast::{Item, Program, TypeRef};
use crate::verified_ir;

pub(super) fn collect_type_layouts(program: &Program) -> Vec<verified_ir::FrontendTypeLayout> {
    use verified_ir::{
        DestructorContract, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField,
        LayoutGenericParameter, LayoutType, LayoutVariant,
    };

    fn lower_type(ty: &TypeRef, parameters: &HashSet<String>) -> LayoutType {
        if ty.args.is_empty() && parameters.contains(&ty.name) {
            return LayoutType::Parameter(ty.name.clone());
        }
        match (ty.name.as_str(), ty.args.len()) {
            ("Unit", 0) => LayoutType::Unit,
            ("Bool", 0) => LayoutType::Bool,
            ("Int8", 0) => LayoutType::I8,
            ("Int16", 0) => LayoutType::I16,
            ("Int32", 0) => LayoutType::I32,
            ("Int" | "Int64", 0) => LayoutType::I64,
            ("UInt8", 0) => LayoutType::U8,
            ("UInt16", 0) => LayoutType::U16,
            ("UInt32", 0) => LayoutType::U32,
            ("UInt" | "UInt64", 0) => LayoutType::U64,
            ("Float32", 0) => LayoutType::F32,
            ("Float" | "Float64", 0) => LayoutType::F64,
            ("Char", 0) => LayoutType::Char,
            ("String", 0) => LayoutType::String,
            ("str" | "Slice", _) => LayoutType::View,
            _ => LayoutType::Named {
                name: ty.name.clone(),
                args: ty
                    .args
                    .iter()
                    .map(|argument| lower_type(argument, parameters))
                    .collect(),
            },
        }
    }

    fn generic_parameters(parameters: &[ast::GenericParam]) -> Vec<LayoutGenericParameter> {
        parameters
            .iter()
            .map(|parameter| LayoutGenericParameter {
                name: parameter.name.clone(),
                bounds: parameter
                    .bounds
                    .iter()
                    .map(|bound| bound.name.clone())
                    .collect(),
            })
            .collect()
    }

    let mut layouts = Vec::new();

    // Builtin network Request is injected by typeck for import net and the
    // C backend already represents it as four owned lg_str fields. Preserve
    // the same verified layout unless the source explicitly defines Request.
    let declares_request = program
        .items
        .iter()
        .any(|item| matches!(item, Item::Struct(declaration) if declaration.name == "Request"));
    if !declares_request {
        layouts.push(FrontendTypeLayout {
            name: "Request".to_string(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: ["method", "path", "body", "headers"]
                    .into_iter()
                    .map(|name| LayoutField {
                        name: name.to_string(),
                        ty: LayoutType::String,
                    })
                    .collect(),
            },
        });
    }

    for item in &program.items {
        match item {
            Item::Struct(declaration) => {
                let parameters = generic_parameters(&declaration.generics);
                let parameter_names = parameters
                    .iter()
                    .map(|parameter| parameter.name.clone())
                    .collect::<HashSet<_>>();
                layouts.push(FrontendTypeLayout {
                    name: declaration.name.clone(),
                    generic_params: parameters,
                    derives_copy: derives_copy(&declaration.attrs),
                    kind: FrontendTypeLayoutKind::Struct {
                        fields: declaration
                            .fields
                            .iter()
                            .map(|field| LayoutField {
                                name: field.name.clone(),
                                ty: lower_type(&field.ty, &parameter_names),
                            })
                            .collect(),
                    },
                });
            }
            Item::Enum(declaration) => {
                let parameters = generic_parameters(&declaration.generics);
                let parameter_names = parameters
                    .iter()
                    .map(|parameter| parameter.name.clone())
                    .collect::<HashSet<_>>();
                layouts.push(FrontendTypeLayout {
                    name: declaration.name.clone(),
                    generic_params: parameters,
                    derives_copy: derives_copy(&declaration.attrs),
                    kind: FrontendTypeLayoutKind::Enum {
                        variants: declaration
                            .variants
                            .iter()
                            .map(|variant| LayoutVariant {
                                name: variant.name.clone(),
                                fields: variant
                                    .fields
                                    .iter()
                                    .enumerate()
                                    .map(|(index, field)| LayoutField {
                                        name: field
                                            .name
                                            .clone()
                                            .unwrap_or_else(|| format!("f{index}")),
                                        ty: lower_type(&field.ty, &parameter_names),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    },
                });
            }
            Item::Extern(external) => {
                for declaration in &external.types {
                    let name = format!("{}.{}", external.module, declaration.name);
                    let kind =
                        if external.abi == ast::ExternAbi::Rust || declaration.fields.is_empty() {
                            // Rust ABI layouts belong to rustc even when the source
                            // contract documents fields; never reinterpret them as C.
                            let destructor = match external.abi {
                                ast::ExternAbi::C => DestructorContract::C {
                                    symbol: crate::ffi_manifest::ffi_drop_symbol(&format!(
                                        "{}.{}",
                                        external.module, declaration.name,
                                    )),
                                },
                                ast::ExternAbi::Rust => DestructorContract::RustNative {
                                    type_path: format!(
                                        "{}::{}",
                                        external.module.replace('.', "::"),
                                        declaration.name
                                    ),
                                },
                            };
                            FrontendTypeLayoutKind::Opaque { destructor }
                        } else {
                            FrontendTypeLayoutKind::Struct {
                                fields: declaration
                                    .fields
                                    .iter()
                                    .map(|field| LayoutField {
                                        name: field.name.clone(),
                                        ty: lower_type(&field.ty, &HashSet::new()),
                                    })
                                    .collect(),
                            }
                        };
                    layouts.push(FrontendTypeLayout {
                        name,
                        generic_params: Vec::new(),
                        derives_copy: false,
                        kind,
                    });
                }
            }
            _ => {}
        }
    }
    layouts.sort_by(|left, right| left.name.cmp(&right.name));
    layouts
}
