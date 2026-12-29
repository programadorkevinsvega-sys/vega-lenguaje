    #[test]
    fn generic_layout_drop_glue_specializes_from_a_concrete_type_argument() {
        let layouts = vec![FrontendTypeLayout {
            name: "Holder".into(),
            generic_params: vec![LayoutGenericParameter {
                name: "T".into(),
                bounds: Vec::new(),
            }],
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field("value", LayoutType::Parameter("T".into()))],
            },
        }];
        let verified = verify_type_layouts(&layouts).expect("plantilla genérica verificable");
        let concrete = LayoutType::Named {
            name: "Holder".into(),
            args: vec![LayoutType::String],
        };

        let physical = compute_type_layout(&verified, &concrete, &TargetDataLayout::x86_64_sysv())
            .expect("layout de Holder[String]");
        assert_eq!((physical.size, physical.align), (24, 8));

        let plan = DropGluePlan::build(&verified, concrete.clone())
            .expect("plan genérico especializado")
            .expect("Holder[String] contiene un recurso");
        assert_eq!(plan.root, concrete);
        assert!(plan.functions.contains_key(&LayoutType::String));
        assert!(plan.functions.values().any(|body| matches!(
            body,
            DropGlueBody::Struct { fields }
                if fields.len() == 1 && fields[0].ty == LayoutType::String
        )));
        assert!(!plan
            .functions
            .keys()
            .any(|ty| matches!(ty, LayoutType::Parameter(_))));
    }

    #[test]
    fn generated_c_drop_glue_executes_real_destructors_exactly_once() {
        use std::process::Command;

        if Command::new("cc").arg("--version").output().is_err() {
            return;
        }

        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Envelope".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let mut c = emit_c_drop_glue_probe(&verified, &plan).expect("emisión C del Drop glue");
        c.push_str(
            r#"
#include <stdio.h>

static int external_drop_count;
static int string_drop_count;
static int drop_order[8];

void vega_probe_Token_drop(void *raw) {
    int *handle = (int *)raw;
    drop_order[external_drop_count++] = *handle;
}

void vega_drop_string(vdl_String *value) {
    if (value->heap) {
        string_drop_count++;
        free((void *)value->ptr);
        value->heap = 0;
    }
}

int main(void) {
    int first = 11;
    int second = 22;
    int third = 33;
    int fourth = 44;

    _Static_assert(sizeof(vdl_String) == 24, "String ABI size mismatch");
    _Static_assert(sizeof(vdl_Inner) == 32, "Inner ABI size mismatch");
    _Static_assert(offsetof(vdl_Inner, f_text) == 8, "Inner field offset mismatch");
    _Static_assert(offsetof(vdl_Envelope, as) == 8, "enum payload offset mismatch");
    _Static_assert(sizeof(vdl_Envelope) == 48, "Envelope ABI size mismatch");

    vdl_Envelope full = {0};
    full.tag = VDL_ENVELOPE_TAG_DATA;
    full.as.Data.f0.f_token.ptr = &first;
    char *owned_text = (char *)malloc(6);
    if (owned_text == NULL) return 10;
    memcpy(owned_text, "owned", 6);
    full.as.Data.f0.f_text.ptr = owned_text;
    full.as.Data.f0.f_text.len = 5;
    full.as.Data.f0.f_text.heap = 1;
    full.as.Data.f1.ptr = &second;
    vdl_drop_Envelope(&full);
    /* A duplicate invocation must not call either nested destructor twice. */
    vdl_drop_Envelope(&full);

    /* The first field, including both of its owners, was moved out. */
    vdl_Envelope partial = {0};
    partial.tag = VDL_ENVELOPE_TAG_DATA;
    partial.as.Data.f0.f_token.ptr = NULL;
    partial.as.Data.f0.f_text.ptr = NULL;
    partial.as.Data.f1.ptr = &third;
    vdl_drop_Envelope(&partial);
    vdl_drop_Envelope(&partial);

    /* Only the payload of Failed is active; Data and Empty are not visited. */
    vdl_Envelope failed = {0};
    failed.tag = VDL_ENVELOPE_TAG_FAILED;
    failed.as.Failed.f0.ptr = &fourth;
    vdl_drop_Envelope(&failed);
    vdl_drop_Envelope(&failed);

    vdl_Envelope empty = {0};
    empty.tag = VDL_ENVELOPE_TAG_EMPTY;
    vdl_drop_Envelope(&empty);

    printf("%d %d %d %d %d %d\n",
        external_drop_count, string_drop_count,
        drop_order[0], drop_order[1], drop_order[2], drop_order[3]);
    return 0;
}
"#,
        );

        let directory =
            std::env::temp_dir().join(format!("vega_drop_glue_c_probe_{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let source = directory.join("probe.c");
        let executable = directory.join("probe");
        std::fs::write(&source, c).unwrap();
        let compiled = Command::new("cc")
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-o"])
            .arg(&executable)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "C Drop probe did not compile:\n{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let run = Command::new(&executable).output().unwrap();
        assert!(
            run.status.success(),
            "C Drop probe failed:\n{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            "4 1 11 22 33 44\n",
            "cada dueño debe destruirse una vez; campos movidos no se destruyen"
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn unresolved_generic_layout_is_never_assigned_a_guessed_size() {
        let layouts = vec![FrontendTypeLayout {
            name: "Box".into(),
            generic_params: vec![LayoutGenericParameter {
                name: "T".into(),
                bounds: vec![],
            }],
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field("value", LayoutType::Parameter("T".into()))],
            },
        }];
        let verified = verify_type_layouts(&layouts).unwrap();
        let unresolved = LayoutType::Named {
            name: "Box".into(),
            args: vec![LayoutType::Parameter("T".into())],
        };
        assert!(
            compute_type_layout(&verified, &unresolved, &TargetDataLayout::x86_64_sysv(),)
                .unwrap_err()
                .contains("especializar")
        );
        let concrete = LayoutType::Named {
            name: "Box".into(),
            args: vec![LayoutType::String],
        };
        let computed =
            compute_type_layout(&verified, &concrete, &TargetDataLayout::x86_64_sysv()).unwrap();
        assert_eq!((computed.size, computed.align), (24, 8));
    }

    #[test]
    fn future_drop_remains_explicitly_deferred_until_async_state_machine_lowering() {
        let verified = verify_type_layouts(&[]).unwrap();
        let future = LayoutType::Named {
            name: "Future".into(),
            args: vec![LayoutType::Named {
                name: "Result".into(),
                args: vec![
                    LayoutType::I64,
                    LayoutType::Named {
                        name: "Error".into(),
                        args: vec![],
                    },
                ],
            }],
        };

        assert!(layout_contains_deferred_async(&verified, &future));
        assert!(
            compute_type_layout(&verified, &future, &TargetDataLayout::x86_64_sysv(),)
                .unwrap_err()
                .contains("state machine async")
        );

        let plan = DropGluePlan::build(&verified, future).unwrap().unwrap();
        assert!(!plan.is_fully_executable());
        assert!(matches!(
            plan.functions.get(&plan.root),
            Some(DropGlueBody::DeferredAsyncFuture { .. })
        ));

        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        let error = execute_drop_glue(&plan, DropValue::Future { handle: 7 }, &mut runtime)
            .expect_err("no se debe simular Drop de un future sin state machine");
        assert!(error.contains("falta el lowering de state machine async"));
        assert!(emit_c_drop_glue_probe(&verified, &plan).is_err());
    }

