use super::plan_model::DropGlueBody;
use super::runtime_model::{ContainerKind, DropRuntime, DropValue};
use crate::frontend_model::{DestructorContract, LayoutType};
use std::collections::BTreeMap;
pub(crate) fn execute_type(
    ty: &LayoutType,
    value: DropValue,
    functions: &BTreeMap<LayoutType, DropGlueBody>,
    runtime: &mut impl DropRuntime,
) -> Result<(), String> {
    let Some(body) = functions.get(ty) else {
        return Ok(());
    };
    match (body, value) {
        (DropGlueBody::DeferredAsyncFuture { .. }, DropValue::Future { handle }) => {
            return Err(format!(
                "Drop de Future diferido (handle {handle}): falta el lowering de state machine async"
            ));
        }
        (DropGlueBody::DeferredAsyncFuture { .. }, value) => {
            return Err(format!(
                "Drop de Future diferido: se recibió {:?}; falta el lowering de state machine async",
                value_kind(&value)
            ));
        }
        (DropGlueBody::String, DropValue::String(value)) => runtime.drop_string(value),
        (DropGlueBody::String, DropValue::StringBuffer { allocation, len }) => {
            if len > allocation.bytes {
                return Err(format!(
                    "Drop glue: StringBuffer length {len} excede su asignación de {} bytes",
                    allocation.bytes
                ));
            }
            runtime.release_allocation(allocation)?;
        }
        (DropGlueBody::Error, DropValue::Error(message)) => runtime.drop_string(message),
        (DropGlueBody::External(DestructorContract::C { symbol }), DropValue::External(handle)) => {
            runtime.drop_external(symbol, handle);
        }
        (
            DropGlueBody::External(DestructorContract::RustNative { type_path }),
            DropValue::External(handle),
        ) => {
            runtime.drop_rust_native(type_path, handle);
        }
        (DropGlueBody::BuiltinHandle { name }, DropValue::External(handle)) => {
            runtime.drop_builtin_handle(name, handle);
        }
        (DropGlueBody::Struct { fields }, DropValue::Struct(mut values)) => {
            for field in fields {
                let slot = values.remove(&field.name).ok_or_else(|| {
                    format!("Drop glue: falta el campo '{}' en el valor", field.name)
                })?;
                if let Some(value) = slot {
                    execute_type(&field.ty, *value, functions, runtime)?;
                }
            }
        }
        (DropGlueBody::Enum { variants }, DropValue::Enum { variant, fields }) => {
            let active = variants
                .iter()
                .find(|candidate| candidate.name == variant)
                .ok_or_else(|| format!("Drop glue: variante '{}' inexistente", variant))?;
            if fields.len() != active.field_count {
                return Err(format!(
                    "Drop glue: variante '{}' esperaba {} campos, recibió {}",
                    variant,
                    active.field_count,
                    fields.len()
                ));
            }
            let mut fields = fields;
            for (index, field_ty) in &active.fields {
                if let Some(value) = fields[*index].take() {
                    execute_type(field_ty, *value, functions, runtime)?;
                }
            }
        }
        (DropGlueBody::Option { payload }, DropValue::Option(value)) => {
            if let (Some(payload_ty), Some(value)) = (payload, value) {
                execute_type(payload_ty, *value, functions, runtime)?;
            }
        }
        (DropGlueBody::Result { ok, error }, DropValue::Result(value)) => match value {
            Ok(value) => {
                if let Some(ok_ty) = ok {
                    execute_type(ok_ty, *value, functions, runtime)?;
                }
            }
            Err(value) => {
                if let Some(error_ty) = error {
                    execute_type(error_ty, *value, functions, runtime)?;
                }
            }
        },
        (DropGlueBody::List { element }, DropValue::List(values)) => {
            let len = values.len();
            if let Some(element_ty) = element {
                for value in values {
                    execute_type(element_ty, value, functions, runtime)?;
                }
            }
            runtime.release_container(ContainerKind::List, len);
        }
        (DropGlueBody::List { element }, DropValue::ListBuffer { storage, elements }) => {
            let len = elements.len();
            for element_value in elements {
                runtime.retire_dynamic_id(element_value.id)?;
                if let Some(element_ty) = element {
                    execute_type(element_ty, element_value.value, functions, runtime)?;
                }
            }
            runtime.release_allocation(storage)?;
            runtime.release_container(ContainerKind::List, len);
        }
        (DropGlueBody::Map { key, value }, DropValue::Map(entries)) => {
            let len = entries.len();
            for (entry_key, entry_value) in entries {
                if let Some(key_ty) = key {
                    execute_type(key_ty, entry_key, functions, runtime)?;
                }
                if let Some(value_ty) = value {
                    execute_type(value_ty, entry_value, functions, runtime)?;
                }
            }
            runtime.release_container(ContainerKind::Map, len);
        }
        (
            DropGlueBody::Map { key, value },
            DropValue::MapBuffer {
                entries_storage,
                index_storage,
                entries,
            },
        ) => {
            let len = entries.len();
            for (key_value, mapped_value) in entries {
                runtime.retire_dynamic_id(key_value.id)?;
                if let Some(key_ty) = key {
                    execute_type(key_ty, key_value.value, functions, runtime)?;
                }
                runtime.retire_dynamic_id(mapped_value.id)?;
                if let Some(value_ty) = value {
                    execute_type(value_ty, mapped_value.value, functions, runtime)?;
                }
            }
            runtime.release_allocation(entries_storage)?;
            runtime.release_allocation(index_storage)?;
            runtime.release_container(ContainerKind::Map, len);
        }
        (_, value) => {
            return Err(format!(
                "Drop glue: valor de runtime incompatible con el tipo {:?}: {:?}",
                ty,
                value_kind(&value)
            ));
        }
    }
    Ok(())
}

fn value_kind(value: &DropValue) -> &'static str {
    match value {
        DropValue::Unit => "Unit",
        DropValue::Bool => "Bool",
        DropValue::I64 => "Int",
        DropValue::F64 => "Float",
        DropValue::String(_) | DropValue::StringBuffer { .. } => "String",
        DropValue::Error(_) => "Error",
        DropValue::External(_) => "External",
        DropValue::Struct(_) => "Struct",
        DropValue::Enum { .. } => "Enum",
        DropValue::Future { .. } => "Future",
        DropValue::Option(_) => "Option",
        DropValue::Result(_) => "Result",
        DropValue::List(_) | DropValue::ListBuffer { .. } => "List",
        DropValue::Map(_) | DropValue::MapBuffer { .. } => "Map",
    }
}
