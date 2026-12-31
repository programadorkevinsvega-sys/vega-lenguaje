use crate::resource_ir::{ResourceIrError, ResourceModuleMetadata};

pub(super) fn verify(
    source: &ResourceModuleMetadata,
    low_level: &ResourceModuleMetadata,
    errors: &mut Vec<ResourceIrError>,
) {
    compare(
        source.declarations == low_level.declarations,
        "declaraciones, ABI y símbolos externos",
        errors,
    );
    compare(
        source.layouts == low_level.layouts,
        "layouts, representación y orden/tipo de campos",
        errors,
    );
    compare(
        source.external_calls == low_level.external_calls,
        "contratos y referencias de llamadas externas",
        errors,
    );
    compare(
        source.external_generics == low_level.external_generics,
        "firmas genéricas externas",
        errors,
    );
    compare(
        source.from_conversions == low_level.from_conversions,
        "conversiones From seleccionadas",
        errors,
    );
    compare(
        source.borrow_contracts == low_level.borrow_contracts,
        "contratos de origen y duración de préstamos",
        errors,
    );
    compare(
        source.specializations == low_level.specializations,
        "identidades y argumentos tipados de especializaciones",
        errors,
    );
    compare(
        source.monomorphized_instances == low_level.monomorphized_instances,
        "instancias concretas y fingerprints de layout/Drop",
        errors,
    );
}

fn compare(preserved: bool, obligation: &str, errors: &mut Vec<ResourceIrError>) {
    if !preserved {
        errors.push(ResourceIrError {
            function: "<módulo>".into(),
            message: format!("Resource low-level no corresponde: {obligation}"),
        });
    }
}
