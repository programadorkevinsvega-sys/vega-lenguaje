mod cfg;
mod function;
mod metadata;
mod values;

use crate::resource_ir::{ResourceIrError, ResourceLowLevelModule, ResourceSsaModule};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn verify(
    source: &ResourceSsaModule,
    low_level: &ResourceLowLevelModule,
) -> Result<(), Vec<ResourceIrError>> {
    let mut errors = Vec::new();
    metadata::verify(&source.metadata, &low_level.metadata, &mut errors);

    let mut lowered_by_name = BTreeMap::new();
    for lowered in &low_level.functions {
        if lowered_by_name
            .insert(lowered.name.as_str(), lowered)
            .is_some()
        {
            errors.push(ResourceIrError {
                function: lowered.name.clone(),
                message: "identidad de función duplicada en Resource low-level".into(),
            });
        }
    }

    let source_names = source
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect::<BTreeSet<_>>();
    for function in &source.functions {
        match lowered_by_name.get(function.name.as_str()) {
            Some(lowered) => {
                function::verify(function, lowered, &mut errors);
            }
            None => errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "falta función en Resource low-level; identidad no preservada".into(),
            }),
        }
    }
    for function in &low_level.functions {
        if !source_names.contains(function.name.as_str()) {
            errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "función Resource low-level sin origen en Resource SSA".into(),
            });
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
