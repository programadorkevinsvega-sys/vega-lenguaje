use super::{
    field, Arc, AtomicUsize, DestructorContract, DropValue, FrontendTypeLayout,
    FrontendTypeLayoutKind, Ordering,
};
use super::{opaque, CountingRuntime, DropGluePlan, LayoutType};
use crate::drop_glue::{
    compute_type_layout, emit_c_drop_glue_probe, execute_drop_glue,
    layout_contains_rust_native_abi, verify_type_layouts, ComputedLayoutKind, DropGlueBody,
    TargetDataLayout,
};

#[test]
fn rust_native_opaque_drop_is_preserved_without_inventing_a_c_layout() {
    let native = FrontendTypeLayout {
        name: "rust_math.Counter".into(),
        generic_params: Vec::new(),
        derives_copy: false,
        kind: FrontendTypeLayoutKind::Opaque {
            destructor: DestructorContract::RustNative {
                type_path: "rust_math::Counter".into(),
            },
        },
    };
    let wrapper = FrontendTypeLayout {
        name: "CounterBox".into(),
        generic_params: Vec::new(),
        derives_copy: false,
        kind: FrontendTypeLayoutKind::Struct {
            fields: vec![field(
                "counter",
                LayoutType::Named {
                    name: "rust_math.Counter".into(),
                    args: vec![],
                },
            )],
        },
    };
    let verified = verify_type_layouts(&[native, wrapper]).unwrap();
    let root = LayoutType::Named {
        name: "CounterBox".into(),
        args: vec![],
    };
    assert!(layout_contains_rust_native_abi(&verified, &root));
    assert!(
        compute_type_layout(&verified, &root, &TargetDataLayout::x86_64_sysv(),)
            .unwrap_err()
            .contains("Rust nativo")
    );

    let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
    assert!(plan.functions.values().any(|body| matches!(
        body,
        DropGlueBody::External(DestructorContract::RustNative { type_path })
            if type_path == "rust_math::Counter"
    )));
    assert!(emit_c_drop_glue_probe(&verified, &plan).is_err());
}

#[test]
fn copy_layout_with_owner_and_unknown_or_missing_types_are_rejected() {
    let invalid_copy = vec![FrontendTypeLayout {
        name: "BadCopy".into(),
        generic_params: Vec::new(),
        derives_copy: true,
        kind: FrontendTypeLayoutKind::Struct {
            fields: vec![field("text", LayoutType::String)],
        },
    }];
    assert!(verify_type_layouts(&invalid_copy).is_err());

    let unknown_field = vec![FrontendTypeLayout {
        name: "Broken".into(),
        generic_params: Vec::new(),
        derives_copy: false,
        kind: FrontendTypeLayoutKind::Struct {
            fields: vec![field(
                "value",
                LayoutType::Named {
                    name: "NotDeclared".into(),
                    args: vec![],
                },
            )],
        },
    }];
    assert!(verify_type_layouts(&unknown_field).is_err());
}

#[test]
fn builtin_error_drop_releases_its_owned_message_once() {
    let verified = verify_type_layouts(&[]).unwrap();
    let root = LayoutType::Named {
        name: "Error".into(),
        args: vec![],
    };
    let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
    let mut runtime = CountingRuntime {
        external_drops: Arc::new(AtomicUsize::new(0)),
        strings_dropped: Arc::new(AtomicUsize::new(0)),
        released_lists: Arc::new(AtomicUsize::new(0)),
        order: Vec::new(),
    };
    execute_drop_glue(&plan, DropValue::Error("owned error".into()), &mut runtime).unwrap();
    assert_eq!(runtime.strings_dropped.load(Ordering::SeqCst), 1);
}

#[test]
fn list_and_map_layouts_include_dynamic_element_identity_storage() {
    let verified = verify_type_layouts(&[]).unwrap();
    let target = TargetDataLayout::x86_64_sysv();

    let list = LayoutType::Named {
        name: "List".into(),
        args: vec![LayoutType::String],
    };
    let list_layout = compute_type_layout(&verified, &list, &target).unwrap();
    assert_eq!((list_layout.size, list_layout.align), (32, 8));

    let map = LayoutType::Named {
        name: "Map".into(),
        args: vec![LayoutType::I64, LayoutType::String],
    };
    let map_layout = compute_type_layout(&verified, &map, &target).unwrap();
    assert_eq!((map_layout.size, map_layout.align), (48, 8));
    let ComputedLayoutKind::Map {
        entry_fields,
        entry_size,
        entry_align,
    } = map_layout.kind
    else {
        panic!("Map debe conservar el layout independiente de sus entradas");
    };
    assert_eq!((entry_size, entry_align), (64, 8));
    assert_eq!(
        entry_fields
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>(),
        vec!["key", "value", "hash", "key_id", "value_id", "live"],
    );
    assert_eq!(entry_fields[3].offset, 40);
    assert_eq!(entry_fields[4].offset, 48);
}

#[test]
fn list_and_result_drop_children_and_release_the_container_once() {
    let layouts = vec![opaque("probe.Token", "vega_probe_Token_drop")];
    let verified = verify_type_layouts(&layouts).unwrap();
    let root = LayoutType::Named {
        name: "Result".into(),
        args: vec![
            LayoutType::Named {
                name: "List".into(),
                args: vec![LayoutType::Named {
                    name: "probe.Token".into(),
                    args: vec![],
                }],
            },
            LayoutType::String,
        ],
    };
    let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
    let mut runtime = CountingRuntime {
        external_drops: Arc::new(AtomicUsize::new(0)),
        strings_dropped: Arc::new(AtomicUsize::new(0)),
        released_lists: Arc::new(AtomicUsize::new(0)),
        order: Vec::new(),
    };
    execute_drop_glue(
        &plan,
        DropValue::Result(Ok(Box::new(DropValue::List(vec![
            DropValue::External(1),
            DropValue::External(2),
        ])))),
        &mut runtime,
    )
    .unwrap();
    assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
    assert_eq!(runtime.released_lists.load(Ordering::SeqCst), 2);
    assert_eq!(runtime.strings_dropped.load(Ordering::SeqCst), 0);
}

#[test]
fn drop_plan_verifier_rejects_a_modified_plan() {
    let layouts = vec![opaque("verify.Token", "vega_verify_Token_drop")];
    let verified = verify_type_layouts(&layouts).unwrap();
    let root = LayoutType::Named {
        name: "verify.Token".into(),
        args: vec![],
    };
    let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
    crate::drop_glue::verify_drop_glue_plan(&verified, &plan).unwrap();
    let mismatched_key = std::collections::BTreeMap::from([(LayoutType::String, plan.clone())]);
    assert!(crate::drop_glue::verify_drop_glue_plans(&verified, &mismatched_key).is_err());

    let mut modified = plan;
    modified.functions.clear();
    assert!(crate::drop_glue::verify_drop_glue_plan(&verified, &modified).is_err());

    let root = LayoutType::Named {
        name: "verify.Token".into(),
        args: vec![],
    };
    let mut incorrect_body = DropGluePlan::build(&verified, root).unwrap().unwrap();
    incorrect_body
        .functions
        .insert(incorrect_body.root.clone(), DropGlueBody::String);
    assert!(crate::drop_glue::verify_drop_glue_plan(&verified, &incorrect_body).is_err());

    let bad_arity = DropGluePlan {
        root: LayoutType::Named {
            name: "Map".into(),
            args: vec![LayoutType::String],
        },
        functions: std::collections::BTreeMap::new(),
    };
    assert!(crate::drop_glue::verify_drop_glue_plan(&verified, &bad_arity).is_err());
}

#[test]
fn drop_plan_verifier_accepts_layout_only_aggregate_metadata() {
    let layouts = vec![FrontendTypeLayout {
        name: "verify.Plain".into(),
        generic_params: Vec::new(),
        derives_copy: false,
        kind: FrontendTypeLayoutKind::Struct {
            fields: vec![field("count", LayoutType::I64)],
        },
    }];
    let verified = verify_type_layouts(&layouts).unwrap();
    let root = LayoutType::Named {
        name: "verify.Plain".into(),
        args: vec![],
    };
    let plan = DropGluePlan {
        root: root.clone(),
        functions: std::collections::BTreeMap::from([(
            root,
            DropGlueBody::Struct {
                fields: vec![crate::drop_glue::DropFieldCall {
                    name: "count".into(),
                    ty: LayoutType::I64,
                }],
            },
        )]),
    };
    crate::drop_glue::verify_drop_glue_plan(&verified, &plan)
        .expect("se valida metadata de layout sin destructor");
}
