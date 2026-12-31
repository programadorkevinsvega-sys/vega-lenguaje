use super::{
    c_owned_type, emit_external_prototypes, emit_layout_drop_glue, emit_map_helpers,
    emit_net_runtime_helpers, emit_opaque_layouts, emit_result_helpers, err, ident,
    is_nominal_owned_type, local_name, specialized_layouts, support_error, BTreeSet,
    FunctionEmitter, HashMap, ParamMode, ResourceSsaModule, Result, Type,
};
pub(super) fn emit_resources(resources: &ResourceSsaModule) -> Result<String> {
    if let Some(reason) = support_error(resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    let functions = resources
        .functions
        .iter()
        .map(|function| (function.name.clone(), function))
        .collect::<HashMap<_, _>>();
    let mut symbols = HashMap::new();
    let mut used = BTreeSet::new();
    for function in &resources.functions {
        let symbol = if function.name == "main" {
            "main".into()
        } else {
            format!("vega_{}", ident(&function.name))
        };
        if !used.insert(symbol.clone()) {
            return Err(err(
                &function.name,
                format!("colisión de símbolo C {}", symbol),
            ));
        }
        symbols.insert(function.name.clone(), symbol);
    }

    let concrete_layouts = specialized_layouts(&resources.metadata, &resources.functions)?;
    let mut output = emit_opaque_layouts(&concrete_layouts)?;
    output.push_str(&emit_net_runtime_helpers(resources));
    output.push_str(&emit_map_helpers(resources));
    output.push_str(&emit_layout_drop_glue(&concrete_layouts)?);
    output.push_str(&emit_result_helpers(resources)?);
    output.push_str(&emit_external_prototypes(resources)?);
    for resource in &resources.functions {
        let return_type = c_owned_type(&resource.return_type, None).ok_or_else(|| {
            err(
                &resource.name,
                "tipo de retorno no soportado por Resource SSA C",
            )
        })?;
        let c_return = if resource.name == "main" {
            "int".to_string()
        } else {
            return_type
        };
        let mut params = Vec::new();
        for parameter in &resource.params {
            let local = resource
                .locals
                .get(parameter.local.0 as usize)
                .ok_or_else(|| err(&resource.name, "parámetro con LocalId inexistente"))?;
            let ty = c_owned_type(&local.1, Some(parameter.mode)).ok_or_else(|| {
                err(
                    &resource.name,
                    "tipo de parámetro no soportado por Resource SSA C",
                )
            })?;
            if parameter.mode == ParamMode::Mut
                && (matches!(&local.1, Type::Bool | Type::I64) || is_nominal_owned_type(&local.1))
            {
                params.push(format!("{} *{}", ty, local_name(parameter.local)));
            } else {
                params.push(format!("{} {}", ty, local_name(parameter.local)));
            }
        }
        output.push_str(&format!(
            "{} {}({});\n",
            c_return,
            symbols[&resource.name],
            if params.is_empty() {
                "void".into()
            } else {
                params.join(", ")
            }
        ));
    }
    output.push('\n');
    for resource in &resources.functions {
        output.push_str(
            &FunctionEmitter::new(
                resource,
                resource,
                &functions,
                &symbols,
                &resources.metadata.external_calls,
                &resources.metadata.external_generics,
                &concrete_layouts,
            )
            .emit()?,
        );
    }
    Ok(output)
}
