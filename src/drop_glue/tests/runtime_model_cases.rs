use super::{
    counting_runtime, field, layouts_fixture, AllocationId, ContainerKind, DropGluePlan, DropValue,
    DynamicDropElement, DynamicElementId, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutType,
    PhysicalRuntime, RuntimeAllocation,
};
use crate::drop_glue::{execute_drop_glue, verify_type_layouts};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

#[test]
fn scalar_fields_are_preserved_while_owned_struct_fields_are_dropped() {
    let mut layouts = layouts_fixture();
    layouts.push(FrontendTypeLayout {
        name: "PrimitiveEnvelope".into(),
        generic_params: Vec::new(),
        derives_copy: false,
        kind: FrontendTypeLayoutKind::Struct {
            fields: vec![
                field("unit", LayoutType::Unit),
                field("bool", LayoutType::Bool),
                field("int", LayoutType::I64),
                field("float", LayoutType::F64),
                field(
                    "token",
                    LayoutType::Named {
                        name: "probe.Token".into(),
                        args: Vec::new(),
                    },
                ),
            ],
        },
    });
    let verified = verify_type_layouts(&layouts).expect("layouts verificados");
    let root = LayoutType::Named {
        name: "PrimitiveEnvelope".into(),
        args: Vec::new(),
    };
    let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
    let value = DropValue::Struct(BTreeMap::from([
        ("unit".into(), Some(Box::new(DropValue::Unit))),
        ("bool".into(), Some(Box::new(DropValue::Bool))),
        ("int".into(), Some(Box::new(DropValue::I64))),
        ("float".into(), Some(Box::new(DropValue::F64))),
        ("token".into(), Some(Box::new(DropValue::External(41)))),
    ]));
    let mut runtime = counting_runtime();

    execute_drop_glue(&plan, value, &mut runtime).expect("Drop del agregado");

    assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 1);
    assert_eq!(runtime.order, vec![41]);
}

#[test]
fn option_and_map_values_drop_their_nested_owned_elements() {
    let verified = verify_type_layouts(&layouts_fixture()).expect("layouts verificados");
    let token = LayoutType::Named {
        name: "probe.Token".into(),
        args: Vec::new(),
    };
    let option = LayoutType::Named {
        name: "Option".into(),
        args: vec![token.clone()],
    };
    let map = LayoutType::Named {
        name: "Map".into(),
        args: vec![token.clone(), token],
    };
    let option_plan = DropGluePlan::build(&verified, option).unwrap().unwrap();
    let map_plan = DropGluePlan::build(&verified, map).unwrap().unwrap();
    let mut runtime = counting_runtime();

    execute_drop_glue(
        &option_plan,
        DropValue::Option(Some(Box::new(DropValue::External(51)))),
        &mut runtime,
    )
    .expect("Drop de Some");
    execute_drop_glue(
        &map_plan,
        DropValue::Map(vec![(DropValue::External(52), DropValue::External(53))]),
        &mut runtime,
    )
    .expect("Drop del mapa instrumentado");

    assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 3);
    assert_eq!(runtime.order, vec![51, 52, 53]);
}

#[test]
fn physical_map_buffer_retires_ids_and_releases_both_allocations() {
    let verified = verify_type_layouts(&layouts_fixture()).expect("layouts verificados");
    let root = LayoutType::Named {
        name: "Map".into(),
        args: vec![LayoutType::I64, LayoutType::Bool],
    };
    let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
    let allocation = |id| RuntimeAllocation {
        id: AllocationId(id),
        bytes: 64,
        align: 8,
    };
    let value = DropValue::MapBuffer {
        entries_storage: allocation(201),
        index_storage: allocation(202),
        entries: vec![(
            DynamicDropElement {
                id: DynamicElementId(1),
                value: DropValue::I64,
            },
            DynamicDropElement {
                id: DynamicElementId(2),
                value: DropValue::Bool,
            },
        )],
    };
    let mut runtime = PhysicalRuntime::default();

    execute_drop_glue(&plan, value, &mut runtime).expect("Drop físico del mapa");

    assert_eq!(
        runtime.events,
        vec![
            "retire:1".to_string(),
            "retire:2".to_string(),
            "free:201".to_string(),
            "free:202".to_string(),
            format!("container:{:?}:1", ContainerKind::Map),
        ]
    );
}

#[test]
fn string_buffer_drop_rejects_a_length_beyond_allocated_bytes() {
    let verified = verify_type_layouts(&layouts_fixture()).expect("layouts verificados");
    let plan = DropGluePlan::build(&verified, LayoutType::String)
        .unwrap()
        .unwrap();
    let value = DropValue::StringBuffer {
        allocation: RuntimeAllocation {
            id: AllocationId(301),
            bytes: 4,
            align: 1,
        },
        len: 5,
    };
    let mut runtime = PhysicalRuntime::default();

    let error = execute_drop_glue(&plan, value, &mut runtime)
        .expect_err("la longitud debe caber en la asignación");

    assert!(error.contains("excede su asignación"));
    assert!(runtime.events.is_empty());
}
