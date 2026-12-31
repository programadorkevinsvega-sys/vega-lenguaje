use super::layout_model::VerifiedTypeLayouts;
use crate::frontend_model::{FrontendTypeLayoutKind, LayoutType};
use std::collections::BTreeSet;
pub(super) fn ident(name: &str) -> String {
    let mut out = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_alphanumeric() || character == '_' {
            if index == 0 && character.is_ascii_digit() {
                out.push('_');
            }
            out.push(character);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "_".into()
    } else {
        out
    }
}

pub(super) fn type_name(ty: &LayoutType) -> Result<String, String> {
    match ty {
        LayoutType::Unit => Ok("uint8_t".into()),
        LayoutType::Bool => Ok("bool".into()),
        LayoutType::I8 => Ok("int8_t".into()),
        LayoutType::I16 => Ok("int16_t".into()),
        LayoutType::I32 => Ok("int32_t".into()),
        LayoutType::I64 => Ok("int64_t".into()),
        LayoutType::U8 => Ok("uint8_t".into()),
        LayoutType::U16 => Ok("uint16_t".into()),
        LayoutType::U32 => Ok("uint32_t".into()),
        LayoutType::U64 => Ok("uint64_t".into()),
        LayoutType::F32 => Ok("float".into()),
        LayoutType::F64 => Ok("double".into()),
        LayoutType::Char => Ok("uint32_t".into()),
        LayoutType::String => Ok("vdl_String".into()),
        LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
            Ok("vdl_String".into())
        }
        LayoutType::Named { name, args } if args.is_empty() => Ok(format!("vdl_{}", ident(name))),
        LayoutType::Named { name, .. } => Err(format!(
            "el probe C todavía no especializa el tipo genérico '{name}'"
        )),
        LayoutType::Parameter(name) => Err(format!(
            "el probe C no puede emitir el parámetro genérico '{name}' sin especializarlo"
        )),
        LayoutType::View => Err("el probe C no emite vistas como campos propietarios".into()),
    }
}

pub(crate) fn emit_type_definition(
    ty: &LayoutType,
    layouts: &VerifiedTypeLayouts,
    emitted: &mut BTreeSet<LayoutType>,
    visiting: &mut BTreeSet<LayoutType>,
    out: &mut String,
) -> Result<(), String> {
    if emitted.contains(ty) {
        return Ok(());
    }
    match ty {
        LayoutType::String => {
            out.push_str(
                "typedef struct { const char *ptr; int64_t len; uint8_t heap; } vdl_String;\n",
            );
            emitted.insert(ty.clone());
            return Ok(());
        }
        LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
            return emit_type_definition(&LayoutType::String, layouts, emitted, visiting, out);
        }
        LayoutType::Named { name, args } if name == "Error" && args.is_empty() => {
            emit_type_definition(&LayoutType::String, layouts, emitted, visiting, out)?;
            out.push_str("typedef struct { vdl_String msg; } vdl_Error;\n");
            emitted.insert(ty.clone());
            return Ok(());
        }
        LayoutType::Named { name, args } if args.is_empty() => {}
        LayoutType::Named { name, .. } => {
            return Err(format!(
                "el probe C no admite el tipo genérico '{name}' sin especializar"
            ));
        }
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
        | LayoutType::Parameter(_)
        | LayoutType::View => return Ok(()),
    }

    if !visiting.insert(ty.clone()) {
        return Err(format!("recursión C por valor no admitida en {:?}", ty));
    }
    let LayoutType::Named { name, .. } = ty else {
        unreachable!()
    };
    let layout = layouts
        .get(name)
        .ok_or_else(|| format!("no existe el layout '{}'", name))?;
    match &layout.kind {
        FrontendTypeLayoutKind::Opaque { .. } => {
            out.push_str(&format!(
                "typedef struct {{ void *ptr; }} vdl_{};\n",
                ident(name)
            ));
        }
        FrontendTypeLayoutKind::Struct { fields } => {
            for field in fields {
                emit_type_definition(&field.ty, layouts, emitted, visiting, out)?;
            }
            out.push_str(&format!("typedef struct vdl_{} {{\n", ident(name)));
            if fields.is_empty() {
                out.push_str("    uint8_t empty_;\n");
            } else {
                for field in fields {
                    out.push_str(&format!(
                        "    {} f_{};\n",
                        type_name(&field.ty)?,
                        ident(&field.name)
                    ));
                }
            }
            out.push_str(&format!("}} vdl_{};\n", ident(name)));
        }
        FrontendTypeLayoutKind::Enum { variants } => {
            for variant in variants {
                for field in &variant.fields {
                    emit_type_definition(&field.ty, layouts, emitted, visiting, out)?;
                }
            }
            out.push_str(&format!(
                "typedef struct vdl_{} {{\n    int tag;\n",
                ident(name)
            ));
            if variants.iter().any(|variant| !variant.fields.is_empty()) {
                out.push_str("    union {\n");
                for variant in variants {
                    if variant.fields.is_empty() {
                        continue;
                    }
                    out.push_str("        struct {\n");
                    for (index, field) in variant.fields.iter().enumerate() {
                        out.push_str(&format!(
                            "            {} f{};\n",
                            type_name(&field.ty)?,
                            index
                        ));
                    }
                    out.push_str(&format!("        }} {};\n", ident(&variant.name)));
                }
                out.push_str("    } as;\n");
            }
            out.push_str(&format!("}} vdl_{};\n", ident(name)));
            out.push_str("enum {\n");
            for (index, variant) in variants.iter().enumerate() {
                out.push_str(&format!(
                    "    VDL_{}_TAG_{} = {},\n",
                    ident(name).to_ascii_uppercase(),
                    ident(&variant.name).to_ascii_uppercase(),
                    index
                ));
            }
            out.push_str("};\n");
        }
    }
    visiting.remove(ty);
    emitted.insert(ty.clone());
    Ok(())
}
