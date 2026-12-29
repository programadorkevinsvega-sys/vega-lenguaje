use super::manifest_validation::{require_optional_text, require_text};
use super::{
    InterfaceDescriptor, LinkDescriptor, ParameterDescriptor, ParameterMode, ResourceOwnership,
    ReturnOwnership, SymbolKind, TypeRepresentation,
};

pub(super) fn validate_interface(interface: &InterfaceDescriptor) -> Result<(), String> {
    if interface.symbols.is_empty() && interface.types.is_empty() {
        return Err("la interfaz FFI no puede estar vacía".to_string());
    }

    let mut symbol_names = std::collections::HashSet::new();
    for symbol in &interface.symbols {
        require_text("interface.symbol.name", &symbol.name)?;
        if !symbol_names.insert(&symbol.name) {
            return Err(format!("símbolo FFI duplicado: {}", symbol.name));
        }

        match symbol.kind {
            SymbolKind::Function if symbol.receiver.is_some() => {
                return Err(format!(
                    "la función {} no puede declarar receiver",
                    symbol.name
                ));
            }
            SymbolKind::Method if symbol.receiver.is_none() => {
                return Err(format!("el método {} requiere receiver", symbol.name));
            }
            SymbolKind::Destructor => {
                let receiver = symbol
                    .receiver
                    .as_ref()
                    .ok_or_else(|| format!("el destructor {} requiere receiver", symbol.name))?;
                if receiver.mode != ParameterMode::Own
                    || symbol.return_type.is_some()
                    || symbol.return_ownership != ReturnOwnership::Trivial
                    || !symbol.parameters.is_empty()
                {
                    return Err(format!(
                        "el destructor {} debe recibir receiver own, sin parámetros ni retorno",
                        symbol.name
                    ));
                }
            }
            _ => {}
        }

        if symbol.return_ownership != ReturnOwnership::Trivial && symbol.return_type.is_none() {
            return Err(format!(
                "el símbolo {} declara retorno propietario/prestado sin return_type",
                symbol.name
            ));
        }

        let mut parameters = std::collections::HashSet::new();
        if let Some(receiver) = &symbol.receiver {
            validate_parameter(receiver, &mut parameters, &symbol.name)?;
        }
        for parameter in &symbol.parameters {
            validate_parameter(parameter, &mut parameters, &symbol.name)?;
        }
    }

    let mut type_names = std::collections::HashSet::new();
    for ty in &interface.types {
        require_text("interface.type.name", &ty.name)?;
        if !type_names.insert(&ty.name) {
            return Err(format!("tipo FFI duplicado: {}", ty.name));
        }
        if ty.representation == TypeRepresentation::View
            && ty.ownership != ResourceOwnership::Borrowed
        {
            return Err(format!(
                "la vista {} debe tener ownership borrowed",
                ty.name
            ));
        }
        if ty.representation == TypeRepresentation::View && ty.destructor.is_some() {
            return Err(format!("la vista {} no puede declarar destructor", ty.name));
        }
        if ty.representation == TypeRepresentation::Opaque
            && ty.ownership == ResourceOwnership::Owned
        {
            require_optional_text(
                &format!("destructor de {}", ty.name),
                ty.destructor.as_deref(),
            )?;
        }
        if let Some(destructor) = &ty.destructor {
            require_text("interface.type.destructor", destructor)?;
        }
        let mut fields = std::collections::HashSet::new();
        for field in &ty.fields {
            require_text("interface.field.name", &field.name)?;
            require_text("interface.field.ty", &field.ty)?;
            if !fields.insert(&field.name) {
                return Err(format!(
                    "campo duplicado {} en tipo {}",
                    field.name, ty.name
                ));
            }
        }
        if ty.representation != TypeRepresentation::Record && !ty.fields.is_empty() {
            return Err(format!(
                "el tipo {} solo puede declarar fields si representation es record",
                ty.name
            ));
        }
    }
    Ok(())
}

fn validate_parameter(
    parameter: &ParameterDescriptor,
    seen: &mut std::collections::HashSet<String>,
    symbol: &str,
) -> Result<(), String> {
    require_text("parameter.name", &parameter.name)?;
    require_text("parameter.ty", &parameter.ty)?;
    if !seen.insert(parameter.name.clone()) {
        return Err(format!(
            "parámetro duplicado {} en símbolo {symbol}",
            parameter.name
        ));
    }
    Ok(())
}

pub(super) fn validate_link(link: &LinkDescriptor) -> Result<(), String> {
    for (field, values) in [
        ("link.libraries", &link.libraries),
        ("link.search_paths", &link.search_paths),
        ("link.arguments", &link.arguments),
    ] {
        for value in values {
            require_text(field, value)?;
        }
    }
    Ok(())
}
