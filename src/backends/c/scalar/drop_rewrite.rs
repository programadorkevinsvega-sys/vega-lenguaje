use super::*;

/// Replaces one generated C function body while respecting strings and comments.
pub(super) fn replace_c_function_body(
    source: &mut String,
    symbol: &str,
    body: &str,
) -> Result<bool, String> {
    let prefix = format!("static inline void {symbol}(");
    let mut search_from = 0;
    let (start, open) = loop {
        let Some(start) = source[search_from..]
            .find(&prefix)
            .map(|offset| search_from + offset)
        else {
            return Ok(false);
        };
        let signature = &source[start..];
        let opening_brace = signature.find('{');
        let semicolon = signature.find(';');
        match (opening_brace, semicolon) {
            (Some(open), Some(end)) if end < open => search_from = start + end + 1,
            (Some(open), _) => break (start, start + open),
            (None, Some(end)) => search_from = start + end + 1,
            (None, None) => {
                return Err(format!("firma C sin cuerpo para '{symbol}'"));
            }
        }
    };
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut index = open;
    let mut state = 0u8; // normal, string, char, line comment, block comment
    let mut escaped = false;
    let mut close = None;
    while index < bytes.len() {
        let byte = bytes[index];
        let next = bytes.get(index + 1).copied();
        match state {
            0 => match (byte, next) {
                (b'"', _) => state = 1,
                (b'\'', _) => state = 2,
                (b'/', Some(b'/')) => {
                    state = 3;
                    index += 1;
                }
                (b'/', Some(b'*')) => {
                    state = 4;
                    index += 1;
                }
                (b'{', _) => depth += 1,
                (b'}', _) => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or_else(|| format!("llaves C desbalanceadas en '{symbol}'"))?;
                    if depth == 0 {
                        close = Some(index);
                        break;
                    }
                }
                _ => {}
            },
            1 | 2 => {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if (state == 1 && byte == b'"') || (state == 2 && byte == b'\'') {
                    state = 0;
                }
            }
            3 => {
                if byte == b'\n' {
                    state = 0;
                }
            }
            4 => {
                if byte == b'*' && next == Some(b'/') {
                    state = 0;
                    index += 1;
                }
            }
            _ => unreachable!(),
        }
        index += 1;
    }
    let close = close.ok_or_else(|| format!("cuerpo C sin cerrar para '{symbol}'"))?;
    let parameter_name = &source[start..open];
    let normalized_body = if parameter_name.contains("*value") {
        body.replace("v->", "value->")
            .replace("(void)v;", "(void)value;")
            .replace("(v)", "(value)")
    } else {
        body.to_string()
    };
    source.replace_range(open..=close, &format!("{{\n{normalized_body}}}"));
    Ok(true)
}

/// Makes every emitted destructor consume its verified recursive plan.
pub(super) fn apply_verified_drop_plans(
    mut generated: String,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    external_c_records: &std::collections::BTreeSet<String>,
) -> Result<String, Vec<CodegenError>> {
    use crate::verified_ir::LayoutType;
    for (root, plan) in plans {
        if plan.root != *root {
            return Err(vec![CodegenError {
                func: "<Drop>".into(),
                msg: format!(
                    "la clave {:?} no coincide con la raíz {:?}",
                    root, plan.root
                ),
            }]);
        }
        if !plan.is_fully_executable() {
            return Err(vec![CodegenError {
                func: "<Drop>".into(),
                msg: format!("el plan {:?} contiene destrucción diferida", root),
            }]);
        }
        for (ty, body) in &plan.functions {
            let symbol = c_drop_symbol_for_layout(ty).ok_or_else(|| {
                vec![CodegenError {
                    func: "<Drop>".into(),
                    msg: format!("no existe símbolo C para el nodo de Drop {:?}", ty),
                }]
            })?;
            // String, Error and standard handles are implemented by runtime.h.
            let runtime_owned = match ty {
                LayoutType::String => true,
                LayoutType::Named { name, args } => {
                    (args.is_empty()
                        && (name == "String"
                            || name == "Error"
                            || name == "Listener"
                            || name == "Conn"))
                        || (name == "List" && args.as_slice() == [LayoutType::I64])
                        || (name == "List" && args.as_slice() == [LayoutType::String])
                        || name == "Option"
                }
                _ => false,
            };
            // These destructors are authoritative runtime primitives. Never
            // replace them with wrappers that would recursively call themselves.
            if runtime_owned {
                continue;
            }
            let body = emit_verified_drop_body(ty, body, external_c_records.contains(&symbol))
                .map_err(|message| {
                    vec![CodegenError {
                        func: "<Drop>".into(),
                        msg: message,
                    }]
                })?;
            match replace_c_function_body(&mut generated, &symbol, &body) {
                Ok(true) => {}
                Ok(false) if runtime_owned => {}
                Ok(false) => {
                    return Err(vec![CodegenError {
                        func: "<Drop>".into(),
                        msg: format!("el backend C no emitió '{symbol}' para el plan {:?}", root),
                    }])
                }
                Err(message) => {
                    return Err(vec![CodegenError {
                        func: "<Drop>".into(),
                        msg: message,
                    }])
                }
            }
        }
    }
    Ok(generated)
}
