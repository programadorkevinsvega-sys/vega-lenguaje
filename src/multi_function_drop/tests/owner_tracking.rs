use super::LocalId;
use super::{DropValue, ExecutionState, PlacePath};
use std::collections::BTreeMap;

#[test]
fn drop_rejects_a_second_destruction_of_the_same_place() {
    let mut state = ExecutionState::default();
    let place = PlacePath {
        local: LocalId(0),
        projections: Vec::new(),
    };
    let value = DropValue::External(77);
    let mut owners = BTreeMap::new();

    state.register_owner_tree(&place, &value, &mut owners);
    state
        .mark_destroyed(&place, &mut owners)
        .expect("el primer Drop consume el propietario activo");

    let error = state
        .mark_destroyed(&place, &mut owners)
        .expect_err("el segundo Drop debe rechazarse");
    assert!(error.contains("Drop sin propietario activo"));
    assert_eq!(state.destroyed.len(), 1);
}
