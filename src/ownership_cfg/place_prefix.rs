use super::{PlacePath, Projection};

pub(super) fn is_prefix(left: &PlacePath, right: &PlacePath) -> bool {
    left.local == right.local
        && left.projections.len() <= right.projections.len()
        && left
            .projections
            .iter()
            .zip(&right.projections)
            .all(|(a, b)| a == b)
}

pub(super) fn places_overlap(left: &PlacePath, right: &PlacePath) -> bool {
    if left.local != right.local {
        return false;
    }
    for (a, b) in left.projections.iter().zip(&right.projections) {
        if a == b {
            continue;
        }
        return match (a, b) {
            (Projection::DynamicIndex, _) | (_, Projection::DynamicIndex) => true,
            (
                Projection::VariantField {
                    variant: left_variant,
                    index: left_index,
                },
                Projection::VariantField {
                    variant: right_variant,
                    index: right_index,
                },
            ) => left_variant == right_variant && left_index == right_index,
            (Projection::Field(_), Projection::Field(_)) => false,
            _ => true,
        };
    }
    true
}
