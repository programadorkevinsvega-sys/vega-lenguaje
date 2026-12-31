use super::*;

/// C emitter for the common low-level scalar SSA module. This path is
/// intentionally independent of the source AST and shares its instruction
/// and terminator semantics with the x86-64 ASM backend.
pub(super) fn generate_low_level_verified(
    module: &crate::verified_ir::ScalarLowLevelModule,
) -> Result<String, Vec<CodegenError>> {
    use crate::verified_ir::Type;

    crate::verified_ir::verify(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR low-level no verificada: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;

    if module.functions.is_empty() {
        return Err(vec![CodegenError {
            func: "<módulo>".into(),
            msg: "el módulo SSA no contiene funciones".into(),
        }]);
    }

    let mut symbols = HashMap::new();
    let mut used_symbols = HashSet::new();
    for function in &module.functions {
        let symbol = if function.name == "main" {
            "main".to_string()
        } else {
            format!("vega_{}", c_ident(&function.name))
        };
        if !used_symbols.insert(symbol.clone())
            || symbols
                .insert(function.name.clone(), symbol.clone())
                .is_some()
        {
            return Err(vec![CodegenError {
                func: function.name.clone(),
                msg: format!("colisión de símbolo C '{}'", symbol),
            }]);
        }
        if function
            .params
            .iter()
            .any(|parameter| parameter.mode != crate::verified_ir::ParamMode::Read)
            || function.params.len() > 6
        {
            return Err(vec![CodegenError {
                func: function.name.clone(),
                msg: "el subset C SSA requiere parámetros read y máximo seis argumentos".into(),
            }]);
        }
        if !matches!(function.return_type, Type::Unit | Type::I64 | Type::Bool)
            || function
                .locals
                .iter()
                .any(|local| !matches!(local.ty, Type::I64 | Type::Bool))
        {
            return Err(vec![CodegenError {
                func: function.name.clone(),
                msg: "el subset C SSA solo representa Unit, Int y Bool".into(),
            }]);
        }
    }
    let Some(main) = module
        .functions
        .iter()
        .find(|function| function.name == "main")
    else {
        return Err(vec![CodegenError {
            func: "<módulo>".into(),
            msg: "el backend C SSA requiere fn main()".into(),
        }]);
    };
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec![CodegenError {
            func: "main".into(),
            msg: "main debe recibir cero parámetros y retornar Unit o Int".into(),
        }]);
    }

    let mut output = String::from(
        "#include <stdint.h>\n#include <stdbool.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <limits.h>\n#include <string.h>\n\n"
    );
    output.push_str("static void vega_scalar_overflow(void) { fputs(\"panic: integer overflow\\n\", stderr); exit(101); }\n\n");

    // Forward declarations allow direct calls regardless of definition order.
    output.push_str(&emit_scalar_function_bodies(module, &symbols)?);

    Ok(output)
}
