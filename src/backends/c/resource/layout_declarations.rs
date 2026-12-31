use super::err;
use super::ident;
use super::layout_drop_name;
use super::layout_move_name;
use super::layout_type_c;
use super::layout_type_ffi_c;
use super::BTreeSet;
use super::Result;
use super::Type;

pub(super) fn emit_opaque_layouts(
    layouts: &[crate::verified_ir::FrontendTypeLayout],
) -> Result<String> {
    use crate::verified_ir::{DestructorContract, FrontendTypeLayoutKind};
    let mut output = String::new();
    let mut ordered_layouts = Vec::with_capacity(layouts.len());
    let mut remaining = layouts.iter().collect::<Vec<_>>();
    let mut complete_names = BTreeSet::new();
    while !remaining.is_empty() {
        let next = remaining.iter().position(|layout| {
            let FrontendTypeLayoutKind::Struct { fields } = &layout.kind else {
                return true;
            };
            fields.iter().all(|field| match &field.ty {
                crate::verified_ir::LayoutType::Named { name, args }
                    if args.is_empty()
                        && layouts.iter().any(|candidate| {
                            candidate.name == *name
                                && matches!(candidate.kind, FrontendTypeLayoutKind::Struct { .. })
                        }) =>
                {
                    complete_names.contains(name)
                }
                _ => true,
            })
        });
        let Some(index) = next else {
            return Err(err(
                "<layouts>",
                "layouts C recursivos por valor sin orden topológico verificable",
            ));
        };
        let layout = remaining.remove(index);
        complete_names.insert(layout.name.clone());
        ordered_layouts.push(layout);
    }
    for layout in &ordered_layouts {
        if matches!(
            layout.name.as_str(),
            "Error" | "Listener" | "Conn" | "String"
        ) {
            continue;
        }
        let name = ident(&layout.name);
        let cty = format!("lg_{}", name);
        output.push_str(&format!("typedef struct {} {};\n", cty, cty));
    }
    for layout in &ordered_layouts {
        if matches!(
            layout.name.as_str(),
            "Error" | "Listener" | "Conn" | "String"
        ) {
            continue;
        }
        let name = ident(&layout.name);
        let cty = format!("lg_{}", name);
        match &layout.kind {
            FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::C { symbol },
            } => {
                output.push_str(&format!("struct {} {{ void *ptr; }};\n", cty));
                output.push_str(&format!("extern void {}(void *);\n", symbol));
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL || source->ptr == NULL) lg_panic(\"move de handle opaco inactivo\"); {} moved = *source; source->ptr = NULL; return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
                output.push_str(&format!(
                    "static inline void {}({} *v) {{ if (v != NULL) lg_runtime_drop_external(&v->ptr, {}); }}\n",
                    layout_drop_name(&layout.name), cty, symbol
                ));
            }
            FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::RustNative { type_path },
            } => {
                return Err(err(
                    "<layouts>",
                    format!(
                        "el backend C no puede destruir el tipo Rust nativo '{}'",
                        type_path
                    ),
                ));
            }
            FrontendTypeLayoutKind::Struct { fields } => {
                output.push_str(&format!("struct {} {{\n", cty));
                for field in fields {
                    let field_type = (if layout.name.contains('.') {
                        layout_type_ffi_c(&field.ty)
                    } else {
                        layout_type_c(&field.ty)
                    })
                    .ok_or_else(|| {
                        err(
                            "<layouts>",
                            format!(
                                "tipo de campo C no soportado: {}.{}: {:?}",
                                layout.name, field.name, field.ty
                            ),
                        )
                    })?;
                    output.push_str(&format!("    {} f_{};\n", field_type, ident(&field.name)));
                }
                output.push_str("};\n");
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL) lg_panic(\"move de struct nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                for (index, variant) in variants.iter().enumerate() {
                    output.push_str(&format!(
                        "enum {{ lg_{}_T_{} = {} }};\n",
                        name,
                        ident(&variant.name),
                        index
                    ));
                }
                output.push_str(&format!("struct {} {{ int tag; union {{\n", cty));
                for variant in variants {
                    output.push_str("    struct {\n");
                    if variant.fields.is_empty() {
                        output.push_str("        uint8_t _empty;\n");
                    }
                    for (index, field) in variant.fields.iter().enumerate() {
                        let field_type = layout_type_c(&field.ty).ok_or_else(|| {
                            err(
                                "<layouts>",
                                format!(
                                    "tipo de campo C no soportado: {}.{}: {:?}",
                                    layout.name, field.name, field.ty
                                ),
                            )
                        })?;
                        output.push_str(&format!("        {} f{};\n", field_type, index));
                    }
                    output.push_str(&format!("    }} {};\n", ident(&variant.name)));
                }
                output.push_str("} as;\n};\n");
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL) lg_panic(\"move de enum nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); source->tag = -1; return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
            }
        }
    }
    for layout in layouts {
        if matches!(
            &layout.kind,
            FrontendTypeLayoutKind::Struct { .. } | FrontendTypeLayoutKind::Enum { .. }
        ) {
            output.push_str(&format!(
                "static inline void {}(lg_{} *value);\n",
                layout_drop_name(&layout.name),
                ident(&layout.name)
            ));
        }
    }
    Ok(output)
}

/// Converts a verified layout field into the concrete Resource SSA type.
pub(super) fn layout_type_resource_type(ty: &crate::verified_ir::LayoutType) -> Option<Type> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Unit => Some(Type::Unit),
        LayoutType::Bool => Some(Type::Bool),
        LayoutType::I64 => Some(Type::I64),
        LayoutType::String => Some(Type::String),
        LayoutType::Named { name, args } => Some(Type::Vega {
            head: name.clone(),
            args: args
                .iter()
                .map(layout_type_resource_type)
                .collect::<Option<Vec<_>>>()?,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        }),
        LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64
        | LayoutType::F32
        | LayoutType::F64
        | LayoutType::Char => Some(Type::Unit),
        LayoutType::Parameter(_) | LayoutType::View => None,
    }
}
