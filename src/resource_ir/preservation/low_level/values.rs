use crate::resource_ir::{
    ResourceIrError, ResourceLowLevelFunction, ResourceSsaFunction, ResourceValueOperation,
};
use std::collections::BTreeMap;

pub(super) fn verify(
    source: &ResourceSsaFunction,
    lowered: &ResourceLowLevelFunction,
    errors: &mut Vec<ResourceIrError>,
) {
    let mut by_id = BTreeMap::new();
    for value in &lowered.values {
        if by_id.insert(value.id, value).is_some() {
            report(
                source,
                format!("ValueId {:?} está duplicado", value.id),
                errors,
            );
        }
    }

    for value in &source.values {
        let Some(low_value) = by_id.get(&value.id) else {
            report(
                source,
                format!("definición/usos de ValueId {:?} desaparecen", value.id),
                errors,
            );
            continue;
        };
        if value.ty != low_value.ty {
            report(
                source,
                format!("tipo de ValueId {:?} fue alterado", value.id),
                errors,
            );
        }
        if value.access != low_value.access {
            report(
                source,
                format!("acceso/ownership de ValueId {:?} fue alterado", value.id),
                errors,
            );
        }
        if value.kind != low_value.kind {
            let obligation = match (&value.kind, &low_value.kind) {
                (ResourceValueOperation::Call { .. }, _) => "callee, firma o argumentos de llamada",
                (_, ResourceValueOperation::Call { .. }) => {
                    "llamada low-level sin origen ni contrato"
                }
                (ResourceValueOperation::Try(_), _) => "operando de propagación Result/Option",
                (ResourceValueOperation::Binary { .. }, _)
                | (ResourceValueOperation::Unary { .. }, _) => {
                    "operador y dependencias de evaluación"
                }
                (ResourceValueOperation::Field { .. }, _)
                | (ResourceValueOperation::Index { .. }, _) => {
                    "proyección de memoria y sus dependencias"
                }
                _ => "operación y dependencias del ValueId",
            };
            report(
                source,
                format!("{obligation} difieren para ValueId {:?}", value.id),
                errors,
            );
        }
    }

    for value in &lowered.values {
        if !source
            .values
            .iter()
            .any(|source_value| source_value.id == value.id)
        {
            report(
                source,
                format!("ValueId {:?} no tiene definición Resource SSA", value.id),
                errors,
            );
        }
    }
}

fn report(source: &ResourceSsaFunction, obligation: String, errors: &mut Vec<ResourceIrError>) {
    errors.push(ResourceIrError {
        function: source.name.clone(),
        message: format!("Resource low-level no corresponde: {obligation}"),
    });
}
