use super::drop_execution::execute_type;
use super::plan_model::DropGluePlan;
use super::runtime_model::{DropRuntime, DropValue};
use crate::frontend_model::LocalId;
use std::collections::BTreeMap;
pub(crate) fn execute_drop_glue(
    plan: &DropGluePlan,
    value: DropValue,
    runtime: &mut impl DropRuntime,
) -> Result<(), String> {
    execute_type(&plan.root, value, &plan.functions, runtime)
}

/// Slot instrumentado de un local propietario durante la ejecución de una ruta
/// CFG elegida. None representa un valor ya movido o destruido; un evento Drop
/// condicional no vuelve a invocar su destructor en ese estado.
pub(crate) type DropPathSlots = BTreeMap<LocalId, Option<DropValue>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropPathExit {
    Return,
    Propagate,
    Unreachable,
}

/// Valor extraído de su lugar de origen por un Move del CFG. El arnés lo
/// devuelve al llamador para que pueda instalarlo en el titular de destino y
/// ejecutar su Drop posterior; nunca lo destruye en el lugar de origen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DropPathDestination {
    /// El valor pasa a un binding o a una proyección del mismo CFG.
    Place(crate::ownership_cfg::PlacePath),
    /// El valor sale como resultado propietario de la función.
    Return,
    /// El resultado de ? abandona la función por la rama de error.
    Propagate,
    /// El valor pasa a un argumento `own` de una llamada.
    CallArgument {
        call: crate::frontend_model::ValueId,
        index: usize,
    },
    /// El valor pasa al receptor `own self` de una llamada.
    CallReceiver {
        call: crate::frontend_model::ValueId,
    },
}

#[derive(Debug)]
pub(crate) struct DropPathTransfer {
    pub(crate) source: crate::ownership_cfg::PlacePath,
    pub(crate) destination: Option<DropPathDestination>,
    pub(crate) value: DropValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DropPathTransferRecord {
    pub(crate) source: crate::ownership_cfg::PlacePath,
    pub(crate) destination: crate::ownership_cfg::PlacePath,
}

#[derive(Debug)]
pub(crate) struct DropPathResult {
    pub(crate) exit: DropPathExit,
    /// Transferencias que salen de esta ejecución, por ejemplo un return o
    /// un argumento own cuyo cuerpo se ejecutará en otra función.
    pub(crate) transfers: Vec<DropPathTransfer>,
    /// Transferencias instaladas en el nuevo titular dentro de esta ruta.
    pub(crate) installed_transfers: Vec<DropPathTransferRecord>,
}
