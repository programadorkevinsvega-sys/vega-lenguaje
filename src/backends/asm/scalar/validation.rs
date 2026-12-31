use std::collections::HashMap;

use super::{symbol, ARG_REGS};

pub(super) fn validate_module(
    module: &crate::verified_ir::ScalarLowLevelModule,
) -> Result<HashMap<String, String>, Vec<String>> {
    use crate::verified_ir::Type;

    crate::verified_ir::verify(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| {
                format!(
                    "backend ASM: IR low-level no verificada en '{}': {}",
                    error.function, error.message
                )
            })
            .collect::<Vec<_>>()
    })?;
    if module.functions.is_empty() {
        return Err(vec![
            "backend ASM: el módulo low-level no contiene funciones".into(),
        ]);
    }

    let mut symbols = HashMap::new();
    let mut used_symbols = HashMap::new();
    for function in &module.functions {
        let asm_symbol = symbol(&function.name);
        if symbols
            .insert(function.name.clone(), asm_symbol.clone())
            .is_some()
            || used_symbols
                .insert(asm_symbol.clone(), function.name.clone())
                .is_some()
        {
            return Err(vec![format!(
                "backend ASM: colisión de símbolo para '{}'",
                function.name
            )]);
        }
        if function.params.len() > ARG_REGS.len()
            || function
                .params
                .iter()
                .any(|parameter| parameter.mode != crate::verified_ir::ParamMode::Read)
        {
            return Err(vec![format!(
                "backend ASM: parámetros fuera del ABI scalar read en '{}'",
                function.name
            )]);
        }
        if !matches!(function.return_type, Type::Unit | Type::I64 | Type::Bool)
            || function
                .locals
                .iter()
                .any(|local| !matches!(local.ty, Type::I64 | Type::Bool))
        {
            return Err(vec![format!(
                "backend ASM: tipos fuera del subset Int/Bool/Unit en '{}'",
                function.name
            )]);
        }
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }
    let main = module
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec![
            "backend ASM: main debe recibir cero parámetros y retornar Unit o Int".into(),
        ]);
    }

    Ok(symbols)
}
