use super::*;

pub(super) fn c_drop_symbol_for_layout(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;

    fn mangle(ty: &LayoutType) -> Option<String> {
        match ty {
            LayoutType::Unit => Some("Unit".into()),
            LayoutType::Bool => Some("Bool".into()),
            LayoutType::I8 => Some("I8".into()),
            LayoutType::I16 => Some("I16".into()),
            LayoutType::I32 => Some("I32".into()),
            LayoutType::I64 => Some("Int".into()),
            LayoutType::U8 => Some("U8".into()),
            LayoutType::U16 => Some("U16".into()),
            LayoutType::U32 => Some("U32".into()),
            LayoutType::U64 => Some("U64".into()),
            LayoutType::F32 => Some("F32".into()),
            LayoutType::F64 => Some("Float".into()),
            LayoutType::Char => Some("Char".into()),
            LayoutType::String => Some("Str".into()),
            LayoutType::Parameter(_) | LayoutType::View => None,
            LayoutType::Named { name, args } => {
                let base = match name.as_str() {
                    "String" => "Str".into(),
                    "Error" => "Error".into(),
                    "List" | "Option" | "Result" | "Map" => {
                        let suffixes = args.iter().map(mangle).collect::<Option<Vec<_>>>()?;
                        format!("{}_{}", name, suffixes.join("_"))
                    }
                    _ if args.is_empty() => c_ident(name),
                    _ => {
                        let suffixes = args.iter().map(mangle).collect::<Option<Vec<_>>>()?;
                        format!("{}_{}", c_ident(name), suffixes.join("_"))
                    }
                };
                Some(base)
            }
        }
    }

    match ty {
        LayoutType::String => Some("lg_drop_str".into()),
        LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
            Some("lg_drop_str".into())
        }
        _ => Some(format!("lg_drop_{}", mangle(ty)?)),
    }
}

pub(super) fn c_owned_drop_symbol_for_layout(
    ty: &crate::verified_ir::LayoutType,
) -> Option<String> {
    use crate::verified_ir::LayoutType;

    match ty {
        LayoutType::Named { name, args } if name == "List" && args.len() == 1 => {
            match args.first()? {
                LayoutType::I64 => Some("lg_owned_list_i64_drop".into()),
                LayoutType::String => Some("lg_drop_List_Str".into()),
                LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
                    Some("lg_drop_List_Str".into())
                }
                _ => {
                    let raw = c_drop_symbol_for_layout(ty)?;
                    let suffix = raw.strip_prefix("lg_drop_List_")?;
                    Some(format!("lg_owned_list_{suffix}_drop"))
                }
            }
        }
        LayoutType::Named { name, .. } if name == "Map" => {
            let raw = c_drop_symbol_for_layout(ty)?;
            Some(format!("lg_owned_{}_drop", raw.strip_prefix("lg_drop_")?))
        }
        _ => c_drop_symbol_for_layout(ty),
    }
}

/// Builds the final C destructor bodies from verified DropGluePlan nodes.
/// The AST emitter still owns type declarations and ordinary operations, but it
/// no longer decides how an owned value is destroyed.
pub(super) fn emit_verified_drop_body(
    ty: &crate::verified_ir::LayoutType,
    body: &crate::drop_glue::DropGlueBody,
    external_c_record: bool,
) -> Result<String, String> {
    use crate::drop_glue::DropGlueBody as Body;
    use crate::verified_ir::{DestructorContract, LayoutType};

    let child_drop = |child: &LayoutType| {
        let symbol = match child {
            LayoutType::String => Some("lg_owned_str_drop".into()),
            LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
                Some("lg_owned_str_drop".into())
            }
            _ => c_owned_drop_symbol_for_layout(child),
        };
        symbol.ok_or_else(|| format!("no hay símbolo C para el Drop hijo {child:?}"))
    };
    let child_needs_drop = |child: &LayoutType| {
        !matches!(
            child,
            LayoutType::Unit
                | LayoutType::Bool
                | LayoutType::I8
                | LayoutType::I16
                | LayoutType::I32
                | LayoutType::I64
                | LayoutType::U8
                | LayoutType::U16
                | LayoutType::U32
                | LayoutType::U64
                | LayoutType::F32
                | LayoutType::F64
                | LayoutType::Char
        )
    };
    let mut out = String::from("    (void)v;\n");
    match body {
        Body::String => out.push_str("    lg_drop_str(v);\n"),
        Body::Error => out.push_str("    lg_drop_str(&v->msg);\n"),
        Body::External(DestructorContract::C { symbol }) => {
            out.push_str(&format!(
                "    lg_runtime_drop_external(&v->ptr, {symbol});\n"
            ));
        }
        Body::External(DestructorContract::RustNative { type_path }) => {
            return Err(format!(
                "el backend C no puede ejecutar Drop Rust nativo para '{type_path}'"
            ));
        }
        Body::BuiltinHandle { name } => {
            if name != "Listener" && name != "Conn" {
                return Err(format!("handle builtin sin adaptador C: '{name}'"));
            }
            out.push_str(&format!("    lg_drop_{name}(v);\n"));
        }
        Body::Struct { fields } => {
            for field in fields {
                if field.ty == LayoutType::String && external_c_record {
                    out.push_str(&format!(
                        "    lg_drop_str(&v->f_{});\n",
                        c_ident(&field.name)
                    ));
                } else if field.ty == LayoutType::String {
                    out.push_str(&format!(
                        "    lg_owned_str_drop(&v->f_{});\n",
                        c_ident(&field.name)
                    ));
                } else {
                    if child_needs_drop(&field.ty) {
                        let drop = child_drop(&field.ty)?;
                        out.push_str(&format!("    {drop}(&v->f_{});\n", c_ident(&field.name)));
                    }
                }
            }
        }
        Body::Enum { variants } => {
            let tag_base = c_drop_symbol_for_layout(ty)
                .and_then(|symbol| symbol.strip_prefix("lg_drop_").map(str::to_owned))
                .ok_or_else(|| format!("no se puede derivar el tag C de {ty:?}"))?;
            out.push_str("    switch (v->tag) {\n");
            for variant in variants {
                out.push_str(&format!(
                    "    case lg_{tag_base}_T_{}:\n",
                    c_ident(&variant.name)
                ));
                for (index, field_ty) in &variant.fields {
                    if *field_ty == LayoutType::String {
                        out.push_str(&format!(
                            "        lg_owned_str_drop(&v->as.{}.f{});\n",
                            c_ident(&variant.name),
                            index
                        ));
                    } else {
                        if child_needs_drop(field_ty) {
                            let drop = child_drop(field_ty)?;
                            out.push_str(&format!(
                                "        {drop}(&v->as.{}.f{});\n",
                                c_ident(&variant.name),
                                index
                            ));
                        }
                    }
                }
                out.push_str("        break;\n");
            }
            out.push_str("    default: break;\n    }\n    v->tag = -1;\n");
        }
        Body::Option { payload } => {
            if let Some(payload) = payload {
                let drop = child_drop(payload)?;
                out.push_str(&format!(
                    "    if (v->is_some) {{ {drop}(&v->value); v->is_some = false; }}\n"
                ));
            }
        }
        Body::Result { ok, error } => {
            out.push_str("    if (v->ok) {\n");
            if let Some(ok) = ok {
                out.push_str(&format!("        {}(&v->as.ok_v);\n", child_drop(ok)?));
            }
            out.push_str("    } else {\n");
            if let Some(error) = error {
                out.push_str(&format!("        {}(&v->as.err_v);\n", child_drop(error)?));
            }
            out.push_str("    }\n    v->ok = false;\n");
        }
        Body::List { element } => {
            out.push_str("    for (int64_t i = v->len; i-- > 0;) {\n");
            out.push_str("        lg_runtime_retire_id(&v->ids[i]);\n");
            if let Some(element) = element {
                out.push_str(&format!("        {}(&v->ptr[i]);\n", child_drop(element)?));
            }
            out.push_str("    }\n");
            out.push_str("    lg_runtime_release_list_storage(v->ptr, v->ids);\n");
            out.push_str("    v->ptr = NULL; v->ids = NULL; v->len = 0; v->cap = 0;\n");
        }
        Body::Map { key, value } => {
            out.push_str("    for (int64_t i = v->n; i-- > 0;) {\n");
            out.push_str("        if (v->ents[i].live) {\n");
            out.push_str("            lg_runtime_retire_id(&v->ents[i].value_id);\n");
            if let Some(value) = value {
                out.push_str(&format!(
                    "            {}(&v->ents[i].val);\n",
                    child_drop(value)?
                ));
            }
            out.push_str("            lg_runtime_retire_id(&v->ents[i].key_id);\n");
            if let Some(key) = key {
                out.push_str(&format!(
                    "            {}(&v->ents[i].key);\n",
                    child_drop(key)?
                ));
            }
            out.push_str("            v->ents[i].live = 0;\n        }\n    }\n");
            out.push_str("    lg_runtime_release_map_storage(v->ents, v->idx);\n");
            out.push_str("    v->ents = NULL; v->idx = NULL; v->n = 0; v->ecap = 0; v->icap = 0; v->len = 0;\n");
        }
        Body::DeferredAsyncFuture { .. } => {
            return Err("Drop de Future diferido hasta el lowering async".into());
        }
    }
    Ok(out)
}
