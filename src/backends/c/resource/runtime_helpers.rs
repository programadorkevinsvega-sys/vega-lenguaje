use super::c_owned_drop;
use super::c_owned_type;
use super::err;
use super::external_abi_type;
use super::external_generic_symbol;
use super::external_method_name;
use super::external_symbol;
use super::is_nominal_owned_type;
use super::is_supported_result;
use super::result_types;
use super::type_mangle;
use super::BTreeMap;
use super::BTreeSet;
use super::ParamMode;
use super::ResourceSsaModule;
use super::Result;
use super::Type;

pub(super) fn emit_result_helpers(resources: &ResourceSsaModule) -> Result<String> {
    let mut results = BTreeSet::new();
    let mut collect = |ty: &Type| {
        if is_supported_result(ty) {
            results.insert(ty.clone());
        }
    };
    for function in &resources.functions {
        collect(&function.return_type);
        for (_, local_ty, _) in &function.locals {
            collect(local_ty);
        }
        for value in &function.values {
            collect(&value.ty);
        }
    }
    if results.is_empty() {
        return Ok(String::new());
    }

    let mut output = String::from(
        "static inline lg_Error lg_move_Error(lg_Error *source) { if (source == NULL) lg_panic(\"move Error nulo\"); lg_str_validate(source->msg); lg_Error moved = *source; memset(source, 0, sizeof(*source)); return moved; }\n",
    );
    for ty in results {
        let (ok, error) = result_types(&ty).expect("collected Result type");
        let name = format!("lg_{}", type_mangle(&ty).expect("supported Result mangle"));
        let ok_type = c_owned_type(ok, None)
            .ok_or_else(|| err("<Result>", format!("payload Ok sin C: {:?}", ok)))?;
        let error_type = c_owned_type(error, None)
            .ok_or_else(|| err("<Result>", format!("payload Err sin C: {:?}", error)))?;
        output.push_str(&format!(
            "typedef struct {{ bool ok; union {{ {} ok_v; {} err_v; }} as; }} {};\n",
            ok_type, error_type, name
        ));
        output.push_str(&format!(
            "static inline {} lg_move_{}({} *source) {{ if (source == NULL) lg_panic(\"move Result nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); return moved; }}\n",
            name,
            type_mangle(&ty).expect("supported Result mangle"),
            name,
            name
        ));
        let mut drop_ok = String::new();
        if let Some(drop) = c_owned_drop(ok) {
            drop_ok = format!("{}(&value->as.ok_v);", drop);
        }
        let drop_error = c_owned_drop(error)
            .map(|drop| format!("{}(&value->as.err_v);", drop))
            .unwrap_or_default();
        output.push_str(&format!(
            "static inline void lg_drop_{}({} *value) {{ if (value == NULL) return; if (value->ok) {{ {} }} else {{ {} }} memset(value, 0, sizeof(*value)); }}\n",
            type_mangle(&ty).expect("supported Result mangle"),
            name,
            drop_ok,
            drop_error
        ));
    }
    Ok(output)
}

pub(super) fn emit_net_runtime_helpers(resources: &ResourceSsaModule) -> String {
    let calls = resources
        .functions
        .iter()
        .flat_map(|function| &function.values);
    let needs_net = calls.clone().any(|value| {
        matches!(
            &value.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { name, .. }, ..
            } if matches!(name.as_str(), "accept" | "read_request" | "respond")
        ) || matches!(
            &value.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Named(name), ..
            } if matches!(name.as_str(), "net.listen" | "net::listen")
        )
    });
    if !needs_net {
        return String::new();
    }
    let needs_owned_runtime_str = resources
        .functions
        .iter()
        .flat_map(|function| &function.values)
        .any(|value| {
            matches!(
                &value.kind,
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Method { name, .. }, ..
                } if name == "read_request"
            )
        });
    let mut output = String::from(
        "static inline lg_Listener lg_move_Listener(lg_Listener *source) { if (source == NULL || source->fd < 0) lg_panic(\"move de Listener inactivo\"); lg_Listener moved = *source; source->fd = -1; return moved; }\nstatic inline lg_Conn lg_move_Conn(lg_Conn *source) { if (source == NULL || source->fd < 0) lg_panic(\"move de Conn inactiva\"); lg_Conn moved = *source; source->fd = -1; return moved; }\n",
    );
    if needs_owned_runtime_str {
        output.push_str("static inline lg_owned_str lg_owned_str_from_runtime(lg_str value) { lg_owner_id owner = lg_dynamic_owner_id_next(); return lg_owned_str_init(value, owner.function, owner.index, owner.kind); }\n");
    }
    output
}

pub(super) fn emit_external_prototypes(resources: &ResourceSsaModule) -> Result<String> {
    let mut signatures = BTreeMap::<String, String>::new();
    for function in &resources.functions {
        for expression in &function.values {
            let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Named(name),
                arguments,
                argument_modes,
                expected_argument_types,
                ..
            } = &expression.kind
            else {
                continue;
            };
            if !resources.metadata.external_calls.contains(name)
                || matches!(
                    name.as_str(),
                    "fs.exists"
                        | "fs.read_to_string"
                        | "fs.write"
                        | "fs::exists"
                        | "fs::read_to_string"
                        | "fs::write"
                )
            {
                continue;
            }
            if arguments.len() != expected_argument_types.len()
                || arguments.len() != argument_modes.len()
            {
                return Err(err(
                    &function.name,
                    format!("firma externa incompleta para {}", name),
                ));
            }
            let mut params = Vec::new();
            for (ty, mode) in expected_argument_types.iter().zip(argument_modes) {
                let cty = external_abi_type(ty, *mode).ok_or_else(|| {
                    err(
                        &function.name,
                        format!("tipo de parámetro externo no soportado: {:?}", ty),
                    )
                })?;
                params.push(cty);
            }
            let ret = c_owned_type(&expression.ty, None).ok_or_else(|| {
                err(
                    &function.name,
                    format!("retorno externo no soportado: {:?}", expression.ty),
                )
            })?;
            let specialized = external_generic_symbol(
                &resources.metadata.external_generics,
                name,
                expected_argument_types,
                &expression.ty,
            );
            if resources
                .metadata
                .external_generics
                .iter()
                .any(|declaration| declaration.name == *name)
                && specialized.is_none()
            {
                return Err(err(
                    &function.name,
                    format!(
                        "no se pudo derivar una especialización C verificada para {}",
                        name
                    ),
                ));
            }
            let symbol = specialized.unwrap_or_else(|| external_symbol(name));
            let signature = format!(
                "extern {} {}({});\n",
                ret,
                symbol,
                if params.is_empty() {
                    "void".into()
                } else {
                    params.join(", ")
                }
            );
            if let Some(previous) = signatures.insert(symbol.clone(), signature.clone()) {
                if previous != signature {
                    return Err(err(
                        &function.name,
                        format!("firmas externas incompatibles para {}", name),
                    ));
                }
            }
        }
    }
    for function in &resources.functions {
        for expression in &function.values {
            let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                arguments,
                receiver_mode: Some(receiver_mode),
                argument_modes,
                expected_argument_types,
            } = &expression.kind
            else {
                continue;
            };
            let receiver_type = &function
                .values
                .iter()
                .find(|value| value.id == *receiver)
                .ok_or_else(|| err(&function.name, "receptor externo inexistente"))?
                .ty;
            let Some(external_name) =
                external_method_name(&resources.metadata.external_calls, receiver_type, name)
            else {
                continue;
            };
            if !is_nominal_owned_type(receiver_type)
                || arguments.len() != expected_argument_types.len()
                || arguments.len() != argument_modes.len()
            {
                return Err(err(
                    &function.name,
                    format!("firma externa de método inválida: {}", external_name),
                ));
            }
            let receiver_c = c_owned_type(receiver_type, None)
                .ok_or_else(|| err(&function.name, "handle externo sin tipo C"))?;
            let mut params = vec![if *receiver_mode == ParamMode::Mut {
                format!("{} *", receiver_c)
            } else {
                receiver_c
            }];
            for (ty, mode) in expected_argument_types.iter().zip(argument_modes) {
                let cty = if is_nominal_owned_type(ty) {
                    c_owned_type(ty, None)
                } else {
                    external_abi_type(ty, *mode)
                }
                .ok_or_else(|| {
                    err(
                        &function.name,
                        format!("parámetro de método externo no soportado: {:?}", ty),
                    )
                })?;
                params.push(if *mode == ParamMode::Mut {
                    format!("{} *", cty)
                } else {
                    cty
                });
            }
            let ret = c_owned_type(&expression.ty, None)
                .ok_or_else(|| err(&function.name, "retorno de método externo no soportado"))?;
            let symbol = external_symbol(&external_name);
            let signature = format!("extern {} {}({});\n", ret, symbol, params.join(", "));
            if let Some(previous) = signatures.insert(symbol.clone(), signature.clone()) {
                if previous != signature {
                    return Err(err(
                        &function.name,
                        format!("firmas externas incompatibles para {}", external_name),
                    ));
                }
            }
        }
    }
    Ok(signatures.into_values().collect())
}
