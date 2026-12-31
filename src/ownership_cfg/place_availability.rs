use super::place_prefix::is_prefix;
use super::{FlowState, FrontendFunction, PlacePath, PlaceState, Projection};

pub(super) fn ensure_place_available(
    state: &FlowState,
    place: &PlacePath,
    function: &FrontendFunction,
    block: u32,
    index: usize,
    errors: &mut Vec<String>,
) -> bool {
    let status = state.state_of(place);
    let root = state.root_state(place.local);
    let partial_move = state.places.iter().any(|(other, status)| {
        other.local == place.local
            && !other.projections.is_empty()
            && (is_prefix(place, other) || is_prefix(other, place))
            && matches!(
                status,
                PlaceState::Moved | PlaceState::Dropped | PlaceState::Maybe
            )
    });
    let variant_ok = place
        .projections
        .iter()
        .enumerate()
        .filter_map(|(index, projection)| match projection {
            Projection::VariantField { variant, .. } => {
                let parent = PlacePath {
                    local: place.local,
                    projections: place.projections[..index].to_vec(),
                };
                Some((parent, variant))
            }
            _ => None,
        })
        .all(|(parent, variant)| {
            state
                .variants
                .get(&parent)
                .is_some_and(|actual| actual == variant)
        });
    if !matches!(status, PlaceState::Initialized)
        || matches!(
            root,
            PlaceState::Moved | PlaceState::Dropped | PlaceState::Uninitialized | PlaceState::Maybe
        )
        || partial_move && place.projections.is_empty()
        || !variant_ok
    {
        let name = function
            .locals
            .get(place.local.0 as usize)
            .map_or("?", |local| local.name.as_str());
        errors.push(format!(
            "ownership CFG: lectura/movimiento inválido de '{}'{:?} en bloque {} instrucción {}",
            name, place.projections, block, index
        ));
        return false;
    }
    true
}
