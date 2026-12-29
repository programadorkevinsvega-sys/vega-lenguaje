use super::*;

fn element(id: u64, role: DynamicElementRole, initialized: bool) -> DynamicElementPlan {
    DynamicElementPlan {
        id: DynamicElementId(id),
        role,
        drop_plan: initialized.then(|| "drop:String".into()),
        initialized,
    }
}

#[test]
fn dynamic_container_drops_initialized_elements_in_reverse_order() {
    let plan = DynamicContainerPlan {
        id: DynamicContainerId(1),
        elements: vec![
            element(10, DynamicElementRole::ListElement, true),
            element(11, DynamicElementRole::ListElement, false),
            element(12, DynamicElementRole::ListElement, true),
        ],
        release_allocator_storage: true,
    };
    assert_eq!(
        plan.destruction_order().unwrap(),
        vec![DynamicElementId(12), DynamicElementId(10)]
    );
}

#[test]
fn dynamic_container_rejects_duplicate_element_ids() {
    let plan = DynamicContainerPlan {
        id: DynamicContainerId(1),
        elements: vec![
            element(10, DynamicElementRole::MapKey, true),
            element(10, DynamicElementRole::MapValue, true),
        ],
        release_allocator_storage: true,
    };
    assert!(plan.verify().unwrap_err()[0].contains("repite el ID"));
}

#[test]
fn monomorphized_instance_requires_concrete_layout_identity() {
    let instance = MonomorphizedInstance {
        function: "consume".into(),
        type_args: vec![ConcreteType::Named {
            path: "List".into(),
            args: vec![ConcreteType::String],
        }],
        layout_fingerprint: "layout:List<String>".into(),
        drop_fingerprint: Some("drop:List<String>".into()),
    };
    assert!(instance.verify().is_ok());
    assert!(instance.requires_drop_glue());
}

#[test]
fn unwind_cleans_frames_in_caller_order_without_duplicate_drops() {
    let plan = UnwindPlan {
        frames: vec![
            UnwindFramePlan {
                frame_id: 2,
                cleanup: vec![FrameCleanup::DropLocal {
                    local_id: 4,
                    drop_plan: "drop:String".into(),
                }],
            },
            UnwindFramePlan {
                frame_id: 1,
                cleanup: vec![FrameCleanup::DropLocal {
                    local_id: 3,
                    drop_plan: "drop:List<String>".into(),
                }],
            },
        ],
    };
    assert_eq!(plan.cleanup_sequence().unwrap().len(), 2);
}

#[test]
fn async_cancellation_requires_exactly_initialized_fields() {
    let plan = AsyncStateMachinePlan {
        state_field_count: 3,
        states: vec![AsyncState {
            state_id: 1,
            initialized_fields: vec![0, 2],
            cancellation_drop_order: vec![2, 0],
        }],
    };
    assert!(plan.verify().is_ok());
}

#[test]
fn async_cancellation_rejects_missing_field_cleanup() {
    let plan = AsyncStateMachinePlan {
        state_field_count: 2,
        states: vec![AsyncState {
            state_id: 0,
            initialized_fields: vec![0, 1],
            cancellation_drop_order: vec![1],
        }],
    };
    assert!(plan.verify().unwrap_err()[0].contains("exactamente"));
}

#[derive(Default)]
struct RecordingRuntime {
    events: Vec<String>,
}

impl LifecycleRuntime for RecordingRuntime {
    fn drop_dynamic_element(
        &mut self,
        container: DynamicContainerId,
        element: DynamicElementId,
        role: DynamicElementRole,
        drop_plan: &str,
    ) {
        self.events.push(format!(
            "element:{}:{}:{role:?}:{drop_plan}",
            container.0, element.0
        ));
    }

    fn release_container_storage(&mut self, container: DynamicContainerId, element_count: usize) {
        self.events
            .push(format!("release:{}:{element_count}", container.0));
    }

    fn end_loan(&mut self, frame: u64, loan_id: u64) {
        self.events.push(format!("loan:{frame}:{loan_id}"));
    }

    fn drop_local(&mut self, frame: u64, local_id: u32, drop_plan: &str) {
        self.events
            .push(format!("local:{frame}:{local_id}:{drop_plan}"));
    }

    fn drop_async_field(&mut self, state: u32, field: u32) {
        self.events.push(format!("async:{state}:{field}"));
    }
}

#[test]
fn container_executor_drops_each_dynamic_id_then_releases_storage() {
    let plan = DynamicContainerPlan {
        id: DynamicContainerId(9),
        elements: vec![
            element(1, DynamicElementRole::MapKey, true),
            element(2, DynamicElementRole::MapValue, true),
        ],
        release_allocator_storage: true,
    };
    let mut runtime = RecordingRuntime::default();
    execute_container_drop(plan, &mut runtime).unwrap();
    assert_eq!(
        runtime.events,
        vec![
            "element:9:2:MapValue:drop:String",
            "element:9:1:MapKey:drop:String",
            "release:9:2",
        ]
    );
}

#[test]
fn unwind_executor_runs_every_frame_cleanup_in_declared_order() {
    let plan = UnwindPlan {
        frames: vec![UnwindFramePlan {
            frame_id: 7,
            cleanup: vec![
                FrameCleanup::EndLoan { loan_id: 4 },
                FrameCleanup::DropLocal {
                    local_id: 3,
                    drop_plan: "drop:String".into(),
                },
            ],
        }],
    };
    let mut runtime = RecordingRuntime::default();
    execute_unwind(plan, &mut runtime).unwrap();
    assert_eq!(runtime.events, vec!["loan:7:4", "local:7:3:drop:String"]);
}

#[test]
fn async_cancellation_executor_drops_only_the_suspended_state_fields() {
    let plan = AsyncStateMachinePlan {
        state_field_count: 3,
        states: vec![AsyncState {
            state_id: 2,
            initialized_fields: vec![0, 2],
            cancellation_drop_order: vec![2, 0],
        }],
    };
    let mut runtime = RecordingRuntime::default();
    execute_async_cancellation(&plan, 2, &mut runtime).unwrap();
    assert_eq!(runtime.events, vec!["async:2:2", "async:2:0"]);
}

#[test]
fn target_profiles_validate_abi_contracts_without_claiming_codegen() {
    assert!(TargetAbiProfile::x86_64_linux().verify().is_ok());
    assert!(TargetAbiProfile::aarch64_linux().verify().is_ok());
    let mut invalid = TargetAbiProfile::aarch64_linux();
    invalid.calling_convention = CallingConvention::SystemV;
    assert!(invalid.verify().is_err());
}
