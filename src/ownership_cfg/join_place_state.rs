use super::place_state::PlaceState;

pub(super) fn join_place_state(left: PlaceState, right: PlaceState) -> PlaceState {
    if left == right {
        return left;
    }
    let left_clean = matches!(
        left,
        PlaceState::Uninitialized | PlaceState::Moved | PlaceState::Dropped
    );
    let right_clean = matches!(
        right,
        PlaceState::Uninitialized | PlaceState::Moved | PlaceState::Dropped
    );
    if left_clean && right_clean {
        PlaceState::Dropped
    } else {
        PlaceState::Maybe
    }
}
