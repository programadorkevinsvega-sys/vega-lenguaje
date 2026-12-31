use super::*;
use crate::resource_ir::{ResourceSsaModule, ResourceValue, ResourceValueOperation};
use crate::verified_ir::{FrontendBinaryOp, Type, ValueId};
use std::process::{Command, Output};

#[path = "resource_value_graph_shared_codegen.rs"]
mod shared_codegen;

const DEPTH: usize = 16_384;
const CHILD_MARKER: &str = "VEGA_DEEP_RESOURCE_GRAPH_CHILD";
const SOURCE: &str = "fn main():\n    marker = \"resource \" + \"path\"\n    print(1)\n";

fn deep_resources() -> ResourceSsaModule {
    let frontend = lower_source(SOURCE);
    let mut resources =
        crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA desde Vega");
    let function = resources
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("main");
    let (call, base) = function
        .values
        .iter()
        .find_map(|value| match &value.kind {
            ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Named(name),
                arguments,
                ..
            } if name == "print" && arguments.len() == 1 => Some((value.id, arguments[0])),
            _ => None,
        })
        .expect("print(Int)");
    let access = function.values[base.0 as usize].access;
    let mut operand = base;
    for _ in 0..DEPTH {
        let id = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
        function.values.push(ResourceValue {
            id,
            ty: Type::I64,
            access,
            kind: ResourceValueOperation::Binary {
                op: FrontendBinaryOp::Add,
                left: operand,
                right: base,
            },
        });
        operand = id;
    }
    let call_value = &mut function.values[call.0 as usize];
    let ResourceValueOperation::Call { arguments, .. } = &mut call_value.kind else {
        panic!("call de print debe conservar su representación Resource");
    };
    arguments[0] = operand;
    resources
}

fn deep_short_circuit_resources() -> ResourceSsaModule {
    let frontend =
        lower_source("fn main():\n    marker = \"resource path\"\n    print(true and true)\n");
    let mut resources =
        crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA desde Vega");
    let function = resources
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("main");
    let base = function
        .values
        .iter()
        .find_map(|value| {
            matches!(value.kind, ResourceValueOperation::Bool(true)).then_some(value.id)
        })
        .expect("literal Bool");
    let access = function.values[base.0 as usize].access;
    let mut operand = base;
    for _ in 0..DEPTH {
        let id = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
        function.values.push(ResourceValue {
            id,
            ty: Type::Bool,
            access,
            kind: ResourceValueOperation::Binary {
                op: FrontendBinaryOp::And,
                left: base,
                right: operand,
            },
        });
        operand = id;
    }
    let call = function
        .values
        .iter_mut()
        .find(|value| {
            matches!(
                &value.kind,
                ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Named(name),
                    ..
                } if name == "print"
            )
        })
        .expect("print");
    let ResourceValueOperation::Call { arguments, .. } = &mut call.kind else {
        unreachable!()
    };
    arguments[0] = operand;
    resources
}

fn run_child(test_name: &str) -> Output {
    Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", test_name, "--nocapture"])
        .env(CHILD_MARKER, "1")
        .output()
        .expect("lanzar el test aislado")
}

fn assert_child_succeeded(test_name: &str) {
    let output = run_child(test_name);
    assert!(
        output.status.success(),
        "child {test_name} failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn compile_and_run(source: &str, extension: &str, name: &str) -> Result<String, String> {
    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_deep_graph_{name}_{}_{}",
        std::process::id(),
        NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).map_err(|error| error.to_string())?;
    let result = (|| {
        let source_path = directory.join(format!("generated.{extension}"));
        let executable = directory.join("generated");
        std::fs::write(&source_path, source).map_err(|error| error.to_string())?;
        let compile = Command::new("cc")
            .args(["-std=gnu11", "-g"])
            .args(if extension == "c" {
                vec!["-fsanitize=address,undefined"]
            } else {
                Vec::new()
            })
            .arg("-o")
            .arg(&executable)
            .arg(&source_path)
            .output()
            .map_err(|error| format!("no se pudo ejecutar cc: {error}"))?;
        if !compile.status.success() {
            return Err(format!(
                "cc falló al compilar {extension} generado:\n{}",
                String::from_utf8_lossy(&compile.stderr)
            ));
        }
        let run = Command::new(&executable)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .env("UBSAN_OPTIONS", "halt_on_error=1")
            .output()
            .map_err(|error| format!("no se pudo ejecutar el binario: {error}"))?;
        if !run.status.success() {
            return Err(format!(
                "binario {extension} falló: {}",
                String::from_utf8_lossy(&run.stderr)
            ));
        }
        Ok(String::from_utf8_lossy(&run.stdout).into_owned())
    })();
    let cleanup = std::fs::remove_dir_all(&directory).map_err(|error| error.to_string());
    match (result, cleanup) {
        (Ok(output), Ok(())) => Ok(output),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(cleanup_error)) => Err(format!("{error}; {cleanup_error}")),
    }
}

#[test]
fn deep_resource_graph_c_emission_child() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let resources = deep_resources();
    crate::resource_ir::verify(&resources).expect("grafo profundo acíclico");
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    crate::verified_backend::verify_resource_bundle(&resources, &low_level)
        .expect("Resource Low-Level profundo verificado");
    let plans = crate::drop_glue::build_resource_module_drop_plans(
        &resources,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .expect("planes Drop");
    let c = crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
        .expect("C debe emitir Resource SSA profundo");
    assert!(c.contains("INT64_C"), "C profundo debe quedar emitido");
    assert_eq!(
        compile_and_run(&c, "c", "deep_resource_graph").expect("ejecutar C profundo"),
        "16385\n"
    );
}

#[test]
fn deep_resource_graph_asm_emission_child() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let resources = deep_resources();
    crate::resource_ir::verify(&resources).expect("grafo profundo acíclico");
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    crate::verified_backend::verify_resource_bundle(&resources, &low_level)
        .expect("Resource Low-Level profundo verificado");
    let plans = crate::drop_glue::build_resource_module_drop_plans(
        &resources,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .expect("planes Drop");

    let asm = crate::asm_codegen::generate_verified_with_resources(&resources, &low_level, &plans)
        .expect("ASM debe emitir Resource SSA profundo");
    assert!(asm.contains(".text"), "ASM profundo debe quedar emitido");
    assert_eq!(
        compile_and_run(&asm, "s", "deep_resource_graph").expect("ejecutar ASM profundo"),
        "16385\n"
    );
}

#[test]
fn deep_right_nested_short_circuit_asm_child() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let resources = deep_short_circuit_resources();
    crate::resource_ir::verify(&resources).expect("Short-circuit acíclico");
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    crate::verified_backend::verify_resource_bundle(&resources, &low_level)
        .expect("Resource Low-Level short-circuit verificado");
    let plans = crate::drop_glue::build_resource_module_drop_plans(
        &resources,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .expect("planes Drop");
    let asm = crate::asm_codegen::generate_verified_with_resources(&resources, &low_level, &plans)
        .expect("ASM short-circuit profundo");
    assert!(asm.contains(".text"));
    assert_eq!(
        compile_and_run(&asm, "s", "short_circuit").expect("ejecutar ASM"),
        "true\n"
    );
}

#[test]
fn c_backend_emits_deep_acyclic_resource_graph_without_stack_overflow() {
    assert_child_succeeded(
        "verified_backend::tests::resource_value_graph_codegen_depth::deep_resource_graph_c_emission_child",
    );
}

#[test]
fn asm_backend_emits_deep_acyclic_resource_graph_without_stack_overflow() {
    assert_child_succeeded(
        "verified_backend::tests::resource_value_graph_codegen_depth::deep_resource_graph_asm_emission_child",
    );
}

#[test]
fn asm_backend_emits_deep_right_nested_short_circuit_without_stack_overflow() {
    assert_child_succeeded(
        "verified_backend::tests::resource_value_graph_codegen_depth::deep_right_nested_short_circuit_asm_child",
    );
}
