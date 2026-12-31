use crate::frontend_model::{FrontendExpressionKind, FrontendFunction, ValueId};
use crate::ownership_cfg::{PlacePath, Projection};

pub(crate) fn drop_path_place_of(function: &FrontendFunction, value: ValueId) -> Option<PlacePath> {
    let expression = function
        .expressions
        .get(value.0 as usize)
        .filter(|expression| expression.id == value)?;
    match &expression.kind {
        FrontendExpressionKind::Local(local) => Some(PlacePath::root(*local)),
        FrontendExpressionKind::Field { base, name } => {
            let mut place = drop_path_place_of(function, *base)?;
            place.projections.push(Projection::Field(name.clone()));
            Some(place)
        }
        FrontendExpressionKind::Index { base, .. } => {
            let mut place = drop_path_place_of(function, *base)?;
            place.projections.push(Projection::DynamicIndex);
            Some(place)
        }
        _ => function
            .temporary_values
            .iter()
            .find(|(temporary, _)| *temporary == value)
            .map(|(_, local)| PlacePath::root(*local)),
    }
}
