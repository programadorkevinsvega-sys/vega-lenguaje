use super::{ContractOrigin, ExternalContract};
use crate::ast::{Mode, TypeRef};

pub(super) fn parse_contract(line: &str) -> Result<ExternalContract, String> {
    let (declaration, options) = match line.split_once(';') {
        Some((left, right)) => (left.trim(), right.trim()),
        None => (line.trim(), ""),
    };
    let (signature, ret_text) = declaration
        .split_once("->")
        .ok_or_else(|| "falta '-> TipoRetorno'".to_string())?;
    let signature = signature.trim();
    let ret = parse_type(ret_text.trim())?;

    let (kind, rest) = signature
        .split_once(' ')
        .ok_or_else(|| "se esperaba 'fn' o 'method'".to_string())?;
    if kind != "fn" && kind != "method" {
        return Err("solo se permiten declaraciones 'fn' o 'method'".to_string());
    }
    let open = rest.find('(').ok_or_else(|| "falta '('".to_string())?;
    let close = rest.rfind(')').ok_or_else(|| "falta ')'".to_string())?;
    if close < open || !rest[close + 1..].trim().is_empty() {
        return Err("firma mal formada".to_string());
    }
    let qualified_name = rest[..open].trim();
    let params = parse_type_list(&rest[open + 1..close])?;
    if qualified_name.is_empty() || qualified_name.contains('*') || qualified_name.contains('?') {
        return Err("el símbolo debe ser exacto; no se permiten comodines".to_string());
    }

    let (receiver, symbol) = if kind == "method" {
        let (receiver, method) = qualified_name
            .rsplit_once('.')
            .ok_or_else(|| "un método requiere Tipo.metodo".to_string())?;
        if receiver.is_empty() || method.is_empty() {
            return Err("receptor o método vacío".to_string());
        }
        (Some(receiver.to_string()), method.to_string())
    } else {
        if !qualified_name.contains('.') {
            return Err("una función externa requiere módulo.función".to_string());
        }
        (None, qualified_name.to_string())
    };

    let mut modes = None;
    let mut self_mode = None;
    let mut from = None;
    for option in options.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (key, value) = option
            .split_once('=')
            .ok_or_else(|| format!("opción inválida '{}'", option))?;
        match key.trim() {
            "modes" => {
                if modes.is_some() {
                    return Err("opción 'modes' duplicada".to_string());
                }
                modes = Some(parse_modes(value.trim())?);
            }
            "self" => {
                if self_mode.is_some() {
                    return Err("opción 'self' duplicada".to_string());
                }
                self_mode = Some(parse_mode(value.trim())?);
            }
            "from" => {
                if from.is_some() {
                    return Err("opción 'from' duplicada".to_string());
                }
                from = Some(match value.trim() {
                    "self" => ContractOrigin::SelfValue,
                    value if value.starts_with("arg") => {
                        let index = value[3..]
                            .parse::<usize>()
                            .map_err(|_| "from debe ser self o argN".to_string())?;
                        ContractOrigin::Param(index)
                    }
                    _ => return Err("from debe ser self o argN".to_string()),
                });
            }
            _ => return Err(format!("opción desconocida '{}'", key.trim())),
        }
    }
    let modes = modes.ok_or_else(|| "falta la lista explícita 'modes='".to_string())?;
    if modes.len() != params.len() {
        return Err(format!(
            "hay {} tipo(s) de parámetro y {} modo(s) de ownership",
            params.len(),
            modes.len()
        ));
    }
    if kind == "method" && self_mode.is_none() {
        return Err("un contrato de método requiere 'self=read|mut|own'".to_string());
    }
    if kind == "fn" && self_mode.is_some() {
        return Err("una función no puede declarar modo de receptor".to_string());
    }
    if let Some(ContractOrigin::Param(index)) = &from {
        if *index >= params.len() {
            return Err(format!("from=arg{} no existe en la firma", index));
        }
    }
    let returns_view = ret.name == "str" || ret.name == "Slice";
    if returns_view && from.is_none() {
        return Err("una función que retorna una vista requiere 'from='".to_string());
    }
    if !returns_view && from.is_some() {
        return Err("'from=' solo se permite cuando el retorno es una vista".to_string());
    }
    if matches!(&from, Some(ContractOrigin::SelfValue)) && kind != "method" {
        return Err("from=self solo se permite en contratos de métodos".to_string());
    }

    Ok(ExternalContract {
        symbol,
        receiver,
        params,
        modes,
        ret,
        self_mode,
        from,
    })
}

fn parse_modes(source: &str) -> Result<Vec<Mode>, String> {
    if source.trim().is_empty() {
        return Ok(Vec::new());
    }
    source
        .split(',')
        .map(|mode| parse_mode(mode.trim()))
        .collect()
}

fn parse_mode(source: &str) -> Result<Mode, String> {
    match source {
        "read" => Ok(Mode::Read),
        "mut" => Ok(Mode::Mut),
        "own" => Ok(Mode::Own),
        _ => Err(format!("modo de ownership inválido '{}'", source)),
    }
}

fn parse_type_list(source: &str) -> Result<Vec<TypeRef>, String> {
    if source.trim().is_empty() {
        return Ok(Vec::new());
    }
    split_top_level(source, ',')
        .into_iter()
        .map(parse_type)
        .collect()
}

fn parse_type(source: &str) -> Result<TypeRef, String> {
    let source = source.trim();
    if source.is_empty() || source.contains('*') || source.contains('?') {
        return Err(format!("tipo inválido o no verificable '{}'", source));
    }
    if let Some(open) = source.find('[') {
        if !source.ends_with(']') {
            return Err(format!("tipo genérico sin cerrar '{}'", source));
        }
        let name = source[..open].trim();
        if !valid_type_name(name) {
            return Err(format!("nombre de tipo inválido '{}'", name));
        }
        let inner = &source[open + 1..source.len() - 1];
        let args = parse_type_list(inner)?;
        if args.is_empty() {
            return Err(format!("el tipo genérico '{}' no tiene argumentos", name));
        }
        Ok(TypeRef {
            name: name.to_string(),
            args,
        })
    } else if valid_type_name(source) {
        Ok(TypeRef {
            name: source.to_string(),
            args: Vec::new(),
        })
    } else {
        Err(format!("nombre de tipo inválido '{}'", source))
    }
}

fn valid_type_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn split_top_level(source: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in source.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if ch == delimiter && depth == 0 => {
                parts.push(source[start..index].trim());
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(source[start..].trim());
    parts
}
