use super::{cfg, values};
use crate::resource_ir::{ResourceIrError, ResourceLowLevelFunction, ResourceSsaFunction};
use crate::verified_ir::BlockId;

pub(super) fn verify(
    source: &ResourceSsaFunction,
    lowered: &ResourceLowLevelFunction,
    errors: &mut Vec<ResourceIrError>,
) {
    compare(
        source,
        "firma/parámetros (identidad LocalId, tipo y modo ABI)",
        source.params == lowered.params,
        errors,
    );
    compare(
        source,
        "parámetros genéricos y bounds de especialización",
        source.generic_params == lowered.generic_params
            && source.generic_bounds == lowered.generic_bounds,
        errors,
    );
    compare(
        source,
        "atributos de función",
        source.attributes == lowered.attributes,
        errors,
    );
    compare(
        source,
        "convención de función async",
        source.is_async == lowered.is_async,
        errors,
    );
    compare(
        source,
        "tipo de retorno",
        source.return_type == lowered.return_type,
        errors,
    );
    compare(
        source,
        "procedencia del retorno prestado",
        source.return_origin == lowered.return_origin,
        errors,
    );
    compare(
        source,
        "OwnerModel: identidades, transferencias, préstamos y obligaciones Drop",
        source.owner_model == lowered.owner_model,
        errors,
    );
    compare(
        source,
        "locales, tipos y modos de parámetros",
        source.locals == lowered.locals,
        errors,
    );
    compare(
        source,
        "slots temporales ValueId → LocalId",
        source.temporary_values == lowered.temporary_values,
        errors,
    );
    compare(
        source,
        "bloque de entrada",
        BlockId(source.entry) == lowered.entry,
        errors,
    );

    values::verify(source, lowered, errors);
    cfg::verify(source, lowered, errors);
}

fn compare(
    source: &ResourceSsaFunction,
    obligation: &str,
    preserved: bool,
    errors: &mut Vec<ResourceIrError>,
) {
    if !preserved {
        errors.push(ResourceIrError {
            function: source.name.clone(),
            message: format!("Resource low-level no corresponde: {obligation}"),
        });
    }
}
