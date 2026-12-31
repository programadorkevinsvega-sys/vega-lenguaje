use super::c_owned_drop;
use super::err;
use super::ident;
use super::is_external_layout_name;
use super::is_scalar_resource_type;
use super::layout_drop_name;
use super::layout_type_resource_type;
use super::Result;
use super::Type;

/// Emits recursive Drop glue after collection helpers have been generated.
pub(super) fn emit_layout_drop_glue(
    layouts: &[crate::verified_ir::FrontendTypeLayout],
) -> Result<String> {
    use crate::verified_ir::FrontendTypeLayoutKind;
    let mut output = String::new();

    for layout in layouts {
        if matches!(&layout.kind, FrontendTypeLayoutKind::Opaque { .. })
            || matches!(
                layout.name.as_str(),
                "Error" | "Listener" | "Conn" | "String"
            )
        {
            continue;
        }
        output.push_str(&format!(
            "static inline void {}(lg_{} *value);\n",
            layout_drop_name(&layout.name),
            ident(&layout.name)
        ));
    }

    for layout in layouts {
        if matches!(&layout.kind, FrontendTypeLayoutKind::Opaque { .. })
            || matches!(
                layout.name.as_str(),
                "Error" | "Listener" | "Conn" | "String"
            )
        {
            continue;
        }
        let cty = format!("lg_{}", ident(&layout.name));
        match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => {
                // Make the owner slot inert before running any user/resource
                // destructor. This gives struct Drop the same at-most-once
                // property as enum Drop and makes already-moved fields safe:
                // a moved field is zeroed by its move operation and the
                // remaining live fields are transferred to this private copy.
                output.push_str(&format!(
                    "static inline void {}({} *value) {{\n    if (value == NULL) return;\n    {} remaining = *value;\n    memset(value, 0, sizeof(*value));\n",
                    layout_drop_name(&layout.name),
                    cty,
                    cty
                ));
                output.push_str("    (void)remaining;\n");
                for field in fields.iter().rev() {
                    let field_ty = layout_type_resource_type(&field.ty).ok_or_else(|| {
                        err(
                            "<layouts>",
                            format!(
                                "no se puede verificar Drop de {}.{}: {:?}",
                                layout.name, field.name, field.ty
                            ),
                        )
                    })?;
                    if is_external_layout_name(&layout.name) && field_ty == Type::String {
                        output.push_str(&format!(
                            "    lg_drop_str(&remaining.f_{});\n",
                            ident(&field.name)
                        ));
                    } else if let Some(drop_fn) = c_owned_drop(&field_ty) {
                        output.push_str(&format!(
                            "    {}(&remaining.f_{});\n",
                            drop_fn,
                            ident(&field.name)
                        ));
                    } else if field_ty.is_resource() && !is_scalar_resource_type(&field_ty) {
                        return Err(err(
                            "<layouts>",
                            format!(
                                "campo propietario sin Drop glue: {}.{} ({:?})",
                                layout.name, field.name, field.ty
                            ),
                        ));
                    }
                }
                output.push_str("}\n");
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                output.push_str(&format!(
                    "static inline void {}({} *value) {{\n    if (value == NULL || value->tag == -1) return;\n    int tag = value->tag;\n    value->tag = -1;\n    switch (tag) {{\n",
                    layout_drop_name(&layout.name),
                    cty
                ));
                for variant in variants {
                    output.push_str(&format!(
                        "        case lg_{}_T_{}:\n",
                        ident(&layout.name),
                        ident(&variant.name)
                    ));
                    for (field_index, field) in variant.fields.iter().enumerate().rev() {
                        let field_ty = layout_type_resource_type(&field.ty).ok_or_else(|| {
                            err(
                                "<layouts>",
                                format!(
                                    "no se puede verificar Drop de {}::{}.{}: {:?}",
                                    layout.name, variant.name, field.name, field.ty
                                ),
                            )
                        })?;
                        if let Some(drop_fn) = c_owned_drop(&field_ty) {
                            output.push_str(&format!(
                                "            {}(&value->as.{}.f{});\n",
                                drop_fn,
                                ident(&variant.name),
                                field_index
                            ));
                        } else if field_ty.is_resource() && !is_scalar_resource_type(&field_ty) {
                            return Err(err(
                                "<layouts>",
                                format!(
                                    "campo propietario sin Drop glue: {}::{}.{} ({:?})",
                                    layout.name, variant.name, field.name, field.ty
                                ),
                            ));
                        }
                    }
                    output.push_str("            break;\n");
                }
                output.push_str(
                    "        default: lg_panic(\"tag enum inválido durante Drop\");\n    }\n}\n",
                );
            }
            FrontendTypeLayoutKind::Opaque { .. } => unreachable!(),
        }
    }
    Ok(output)
}
