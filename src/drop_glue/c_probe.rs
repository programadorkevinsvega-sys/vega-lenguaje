use super::c_probe_helpers::{emit_type_definition, ident, type_name};
use super::layout_model::VerifiedTypeLayouts;
use super::plan_model::{DropGlueBody, DropGluePlan};
use super::plan_verifier::verify_drop_glue_plan;
use crate::frontend_model::{DestructorContract, FrontendTypeLayoutKind, LayoutType};
use std::collections::BTreeSet;
/// Emits a small native C probe from a verified Drop plan. This is an
/// executable conformance harness, not a production backend: unsupported
/// builtin/container representations are rejected rather than approximated.
pub(crate) fn emit_c_drop_glue_probe(
    layouts: &VerifiedTypeLayouts,
    plan: &DropGluePlan,
) -> Result<String, String> {
    verify_drop_glue_plan(layouts, plan).map_err(|errors| errors.join("; "))?;
    let mut out = String::from(
        "#include <stdbool.h>\n#include <stdint.h>\n#include <stddef.h>\n#include <stdlib.h>\n#include <string.h>\n\n\
         typedef struct { const char *ptr; int64_t len; uint8_t heap; } vdl_String;\n\
         extern void vega_drop_string(vdl_String *);\n"
    );
    let mut emitted = BTreeSet::from([LayoutType::String]);
    let mut visiting = BTreeSet::new();
    // Create every concrete storage type required by the Drop graph.
    for ty in plan.functions.keys() {
        emit_type_definition(ty, layouts, &mut emitted, &mut visiting, &mut out)?;
    }
    // External C destructors are declared from their verified contracts;
    // the harness/linker must provide the exact symbol.
    for body in plan.functions.values() {
        if let DropGlueBody::External(DestructorContract::C { symbol }) = body {
            out.push_str(&format!("extern void {}(void *);\n", symbol));
        }
    }
    // A prototype pass makes nested glue independent of declaration ordering.
    for (ty, body) in &plan.functions {
        let name = match ty {
            LayoutType::String => "String".to_string(),
            LayoutType::Named { name, args } if args.is_empty() => name.clone(),
            _ => continue,
        };
        match body {
            DropGlueBody::String
            | DropGlueBody::Error
            | DropGlueBody::External(_)
            | DropGlueBody::BuiltinHandle { .. }
            | DropGlueBody::Struct { .. }
            | DropGlueBody::Enum { .. } => {
                let cty = type_name(ty)?;
                out.push_str(&format!(
                    "static void vdl_drop_{}({} *v);\n",
                    ident(&name),
                    cty
                ));
            }
            _ => {
                return Err(format!(
                    "el probe C no implementa el glue builtin de {:?}",
                    ty
                ))
            }
        }
    }
    out.push('\n');

    for (ty, body) in &plan.functions {
        let name = match ty {
            LayoutType::String => "String".to_string(),
            LayoutType::Named { name, args } if args.is_empty() => name.clone(),
            _ => continue,
        };
        let cty = type_name(ty)?;
        out.push_str(&format!(
            "static void vdl_drop_{}({} *v) {{\n",
            ident(&name),
            cty
        ));
        match body {
            DropGlueBody::String => {
                // lg_drop_str is guarded by heap, and leaves ptr untouched.
                // Checking ptr would call the destructor again on every pass.
                out.push_str("    if (v->heap) { vega_drop_string(v); }\n");
            }
            DropGlueBody::Error => {
                out.push_str("    vdl_drop_String(&v->msg);\n");
            }
            DropGlueBody::External(DestructorContract::C { symbol }) => {
                out.push_str(&format!(
                    "    if (v->ptr != NULL) {{ {}(v->ptr); v->ptr = NULL; }}\n",
                    symbol
                ));
            }
            DropGlueBody::External(DestructorContract::RustNative { .. }) => {
                return Err(format!(
                    "el probe C no invoca destructores Rust nativos para '{}'",
                    name
                ));
            }
            DropGlueBody::BuiltinHandle { .. } => {
                return Err(format!(
                    "el probe C no emite handles builtin para '{}'",
                    name
                ));
            }
            DropGlueBody::Struct { fields } => {
                for field in fields {
                    out.push_str(&format!(
                        "    vdl_drop_{}(&v->f_{});\n",
                        ident(&match &field.ty {
                            LayoutType::String => "String".to_string(),
                            LayoutType::Named { name, .. } => name.clone(),
                            _ => String::new(),
                        }),
                        ident(&field.name)
                    ));
                }
            }
            DropGlueBody::Enum { variants } => {
                let LayoutType::Named {
                    name: type_head, ..
                } = ty
                else {
                    unreachable!()
                };
                let descriptor = layouts
                    .get(type_head)
                    .ok_or_else(|| format!("no existe enum '{}'", type_head))?;
                let FrontendTypeLayoutKind::Enum { variants: declared } = &descriptor.kind else {
                    return Err(format!("'{}' no es enum en su layout", type_head));
                };
                out.push_str("    switch (v->tag) {\n");
                for variant in variants {
                    let tag = declared
                        .iter()
                        .position(|candidate| candidate.name == variant.name)
                        .ok_or_else(|| format!("variante '{}' desapareció", variant.name))?;
                    out.push_str(&format!(
                        "    case VDL_{}_TAG_{}:\n",
                        ident(type_head).to_ascii_uppercase(),
                        ident(&variant.name).to_ascii_uppercase()
                    ));
                    for (index, field_ty) in &variant.fields {
                        let child_name = match field_ty {
                            LayoutType::String => "String".to_string(),
                            LayoutType::Named { name, .. } => name.clone(),
                            _ => {
                                return Err(format!(
                                    "campo de enum no propietario sin glue: {field_ty:?}"
                                ))
                            }
                        };
                        out.push_str(&format!(
                            "        vdl_drop_{}(&v->as.{}.f{});\n",
                            ident(&child_name),
                            ident(&variant.name),
                            index
                        ));
                    }
                    out.push_str("        break;\n");
                    let _ = tag;
                }
                out.push_str("    default: break;\n    }\n");
            }
            _ => return Err(format!("glue no implementado en probe C: {:?}", body)),
        }
        out.push_str("}\n\n");
    }
    Ok(out)
}
