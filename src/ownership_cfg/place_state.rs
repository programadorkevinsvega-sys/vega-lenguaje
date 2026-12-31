#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlaceState {
    Uninitialized,
    Initialized,
    Moved,
    Dropped,
    Maybe,
}
