fn signature_of(function: &Function) -> Signature {
    let params = function
        .params
        .iter()
        .map(|param| {
            let ty = function
                .locals
                .get(param.local.0 as usize)
                .map(|local| local.ty.clone())
                .unwrap_or(Type::Unit);
            (ty, param.mode)
        })
        .collect();

    Signature {
        params,
        return_type: function.return_type.clone(),
    }
}

fn verify_function(
    function: &Function,
    signatures: &BTreeMap<String, Signature>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if function.blocks.is_empty() {
        diagnostics.push(Diagnostic::function(
            function,
            "la función no tiene bloques",
        ));
        return;
    }
    if function.entry.0 as usize >= function.blocks.len() {
        diagnostics.push(Diagnostic::function(
            function,
            "el bloque de entrada no existe",
        ));
        return;
    }

    let mut parameter_modes = BTreeMap::new();
    for parameter in &function.params {
        let Some(local) = function.locals.get(parameter.local.0 as usize) else {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "parámetro referencia un local inexistente: {}",
                    parameter.local.0
                ),
            ));
            continue;
        };
        if parameter_modes
            .insert(parameter.local, parameter.mode)
            .is_some()
        {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "local {} aparece más de una vez como parámetro",
                    parameter.local.0
                ),
            ));
        }
        if local.ty == Type::Unit || local.ty.is_reference() {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el parámetro '{}' tiene un tipo no válido", local.name),
            ));
        }
        if parameter.mode == ParamMode::Mut && !local.mutable {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el parámetro mut '{}' requiere un local mutable",
                    local.name
                ),
            ));
        }
    }

    if !valid_type(&function.return_type) {
        diagnostics.push(Diagnostic::function(
            function,
            format!("tipo de retorno no válido: {:?}", function.return_type),
        ));
    }

    for local in &function.locals {
        if !valid_type(&local.ty) {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el local '{}' declara un tipo no válido: {:?}",
                    local.name, local.ty
                ),
            ));
        }
        if local.ty == Type::Unit || local.ty.is_reference() {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el local '{}' no puede almacenar Unit ni referencias; las referencias son valores temporales de préstamo",
                    local.name
                ),
            ));
        }
        if matches!(&local.ty, Type::Resource(name) if name.trim().is_empty()) {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el local '{}' declara un recurso sin nombre de tipo",
                    local.name
                ),
            ));
        }
    }

    if function.return_type.is_reference() {
        diagnostics.push(Diagnostic::function(
            function,
            "un retorno prestado requiere metadatos de procedencia 'from'; esta versión de IR aún no los representa",
        ));
    }

    let (predecessors, successors, cfg_valid) = build_cfg(function, diagnostics);
    if !cfg_valid {
        return;
    }
    let reachable = reachable_blocks(function.entry, &successors);
    for block in &function.blocks {
        if !reachable.contains(&block.id) {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el bloque {} es inalcanzable", block.id.0),
            ));
        }
    }
    if predecessors
        .get(function.entry.0 as usize)
        .is_some_and(|preds| !preds.is_empty())
    {
        diagnostics.push(Diagnostic::function(
            function,
            "el bloque de entrada no puede tener predecesores",
        ));
    }

    let dominators = compute_dominators(function.entry, &predecessors, &reachable);
    let mut definitions = BTreeMap::new();
    let mut value_types = Vec::new();
    let mut has_value_id = BTreeSet::new();

    for block in &function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            if let Some(result) = &instruction.result {
                if !has_value_id.insert(result.id) {
                    diagnostics.push(Diagnostic::at(
                        function,
                        block.id,
                        Some(index),
                        format!("ValueId {} está definido más de una vez", result.id.0),
                    ));
                    continue;
                }
                let slot = value_types.len();
                value_types.push(result.ty.clone());
                definitions.insert(
                    result.id,
                    Definition {
                        ty_index: slot,
                        block: block.id,
                        instruction: index,
                    },
                );
            }
        }
    }

    let mut borrow_sources = BTreeMap::new();
    for block in &function.blocks {
        for instruction in &block.instructions {
            if let (Some(result), InstructionKind::Borrow { local, kind }) =
                (&instruction.result, &instruction.kind)
            {
                borrow_sources.insert(
                    result.id,
                    Loan {
                        local: *local,
                        kind: *kind,
                    },
                );
            }
        }
    }

    let context = FunctionContext {
        function,
        signatures,
        definitions,
        value_types,
        parameter_modes,
        successors,
        dominators,
        borrow_sources,
    };

    verify_value_uses(&context, diagnostics);
    verify_instruction_types(&context, diagnostics);
    verify_owned_temporaries(&context, diagnostics);
    verify_flow(&context, &reachable, diagnostics);
}
