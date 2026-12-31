use super::super::state::ExecutionContext;
use super::super::state::MAX_CALL_DEPTH;
use crate::drop_glue::DropRuntime;
use crate::ownership_cfg::{self};
use crate::verified_ir::FrontendFunction;
pub(super) fn prepare_selected_path<R: DropRuntime>(
    context: &mut ExecutionContext<'_, R>,
    function: &FrontendFunction,
    depth: usize,
) -> Result<Vec<u32>, String> {
    if depth > MAX_CALL_DEPTH {
        return Err(format!(
            "la ejecución excedió el límite de profundidad de llamadas ({MAX_CALL_DEPTH})"
        ));
    }
    context.state.max_call_depth = context.state.max_call_depth.max(depth);
    if !function.ownership_checked {
        return Err(format!(
            "la función '{}' no tiene hecho de ownership verificado",
            function.name
        ));
    }
    ownership_cfg::verify(function, &function.ownership_cfg).map_err(|errors| {
        format!(
            "CFG de '{}' no verificado: {}",
            function.name,
            errors.join("; ")
        )
    })?;

    let path = context
        .paths
        .get(&function.name)
        .ok_or_else(|| format!("falta la ruta CFG seleccionada para '{}'", function.name))?;
    let cfg = &function.ownership_cfg;
    if path.is_empty() || path[0] != cfg.entry {
        return Err(format!(
            "la ruta de '{}' debe comenzar en su bloque entry",
            function.name
        ));
    }

    Ok(path.clone())
}
