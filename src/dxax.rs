//! Structured output producers consumed by the DX/AX CLI.
//!
//! These responses intentionally report only facts owned by the compiler
//! distribution. They do not claim that backend subsets are complete.

use std::path::Path;

use serde_json::{json, Value};

mod diagnostics;
mod symbols;

pub(crate) use diagnostics::{
    check_result_with_diagnostics, diagnostic_v1, diagnostic_v2, diagnostic_v2_at,
    DiagnosticSourceLocation,
};
pub(crate) use symbols::symbols;

fn compiler() -> Value {
    json!({ "version": env!("CARGO_PKG_VERSION") })
}

pub(crate) fn snapshot() -> String {
    option_env!("VEGA_SOURCE_REVISION")
        .map(str::to_owned)
        .unwrap_or_else(|| format!("lenguaje-{}-working-tree", env!("CARGO_PKG_VERSION")))
}

pub(crate) fn capabilities() -> Value {
    let revision = snapshot();
    json!({
        "schema": "vega.capabilities.v1",
        "compiler": compiler(),
        "snapshot": revision,
        "items": [
            {
                "id": "backend.c",
                "kind": "backend",
                "name": "C",
                "status": "partial",
                "backends": [{
                    "name": "c",
                    "status": "partial",
                    "target": "C toolchain target",
                    "limitations": ["El subconjunto depende de Resource SSA; no implica soporte universal de tipos Vega."]
                }],
                "limitations": ["La capacidad se limita a las operaciones admitidas por Resource SSA y sus pruebas."]
            },
            {
                "id": "backend.asm.x86_64_linux_sysv",
                "kind": "backend",
                "name": "ASM x86-64 Linux System V",
                "status": "partial",
                "backends": [{
                    "name": "asm",
                    "status": "partial",
                    "target": "x86-64 Linux System V/GNU AT&T",
                    "limitations": ["Solo el subconjunto escalar y Resource con lowering ASM explícito."]
                }],
                "limitations": ["No es paridad general con C; las operaciones no soportadas se rechazan."]
            }
        ]
    })
}

pub(crate) fn agent_context(source: &Path) -> Value {
    let source = source
        .canonicalize()
        .unwrap_or_else(|_| source.to_path_buf());
    let root = source
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let module_name = source
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("main");
    let root_text = root.to_string_lossy().into_owned();
    let module_path = source.to_string_lossy().into_owned();
    let capabilities = capabilities()["items"]
        .as_array()
        .expect("capabilities producer returns an array")
        .iter()
        .map(|item| json!({ "id": item["id"], "status": item["status"] }))
        .collect::<Vec<_>>();
    json!({
        "schema": "vega.agent-context.v1",
        "compiler": compiler(),
        "language_version": "0",
        "snapshot": snapshot(),
        "project": {
            "name": root.file_name().and_then(|name| name.to_str()).unwrap_or("vega-project"),
            "root": root_text,
            "manifest": Value::Null,
            "modules_count": 1
        },
        "backend": Value::Null,
        "target": Value::Null,
        "modules": [{ "name": module_name, "path": module_path }],
        "capabilities": capabilities,
        "blocked_by": [],
        "documentation_topics": ["language.v0", "backends.c", "backends.asm"],
        "pagination": { "limit": 64, "returned": 1, "next_page": Value::Null }
    })
}

pub(crate) fn check_result() -> Value {
    json!({
        "schema": "vega.check.v1",
        "ok": true,
        "command": "check",
        "compiler": compiler(),
        "language_version": "0",
        "project": Value::Null,
        "backend": Value::Null,
        "target": Value::Null,
        "diagnostics": [],
        "capabilities_used": [],
        "blocked_by": [],
        "exit_code": 0
    })
}

pub(crate) fn build_result(
    backend: &str,
    target: &str,
    output: &Path,
    kind: &str,
) -> Result<Value, String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(output).map_err(|error| {
        format!(
            "no pude leer el artefacto {} para reportarlo: {error}",
            output.display()
        )
    })?;
    let digest = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(json!({
        "schema": "vega.build.v1",
        "ok": true,
        "command": "build",
        "compiler": compiler(),
        "language_version": "0",
        "backend": backend,
        "target": target,
        "project": Value::Null,
        "diagnostics": [],
        "outputs": [{
            "path": output.to_string_lossy(),
            "kind": kind,
            "sha256": digest,
            "size_bytes": bytes.len(),
            "backend": backend,
            "target": target
        }],
        "capabilities_used": [],
        "blocked_by": [],
        "exit_code": 0,
        "source_revision": snapshot(),
        "toolchain": { "target": target }
    }))
}

pub(crate) fn failed_build_result(backend: &str, target: &str, diagnostics: Vec<Value>) -> Value {
    json!({
        "schema": "vega.build.v1",
        "ok": false,
        "command": "build",
        "compiler": compiler(),
        "language_version": "0",
        "backend": backend,
        "target": target,
        "project": Value::Null,
        "diagnostics": diagnostics,
        "outputs": [],
        "capabilities_used": [],
        "blocked_by": [],
        "exit_code": 1,
        "source_revision": snapshot(),
        "toolchain": { "target": target }
    })
}

pub(crate) fn proof_status() -> Value {
    json!({
        "schema": "vega.proof-status.v1",
        "snapshot": snapshot(),
        "overall_status": "pending",
        "kernel": { "name": "not-integrated", "version": "none", "axiom_policy": "No proof kernel is integrated; no theorem is reported as checked." },
        "obligations": [
            {
                "theorem_id": "vega.source-to-ast.correctness",
                "status": "pending",
                "claim_scope": "Source, lexer, parser, and AST correspondence.",
                "open_goals": 1,
                "message": "No formal certificate is generated or checked for this edge."
            },
            {
                "theorem_id": "vega.frontend-to-resource-ssa.preservation",
                "status": "pending",
                "claim_scope": "Semantic preservation from the analyzed frontend to Resource SSA.",
                "open_goals": 1,
                "message": "This obligation is architectural and remains unproved; implementation tests are not proof certificates."
            },
            {
                "theorem_id": "vega.resource-ssa-to-low-level.preservation",
                "status": "pending",
                "claim_scope": "Preservation from Resource SSA operations and identities to Resource low-level IR.",
                "open_goals": 1,
                "message": "The current structural verifier is not a mathematical proof kernel."
            },
            {
                "theorem_id": "vega.low-level-to-backends.preservation",
                "status": "pending",
                "claim_scope": "Backend semantic preservation for the documented C and ASM subsets.",
                "open_goals": 1,
                "message": "Differential execution and CI are empirical evidence, not proof certificates."
            },
            {
                "theorem_id": "vega.executable-toolchain.preservation",
                "status": "pending",
                "claim_scope": "Generated artifacts, ABI, runtime, linker, target, and execution environment.",
                "open_goals": 1,
                "message": "External toolchain and runtime assumptions are not formally discharged."
            }
        ],
        "limitations": ["Tests and differential execution are empirical evidence, not mathematical proof certificates."]
    })
}

pub(crate) fn test_result(
    case_id: &str,
    status: &str,
    backend: &str,
    target: &str,
    duration_ms: u128,
    exit_code: i32,
    message: &str,
) -> Value {
    let passed = usize::from(status == "passed");
    let failed = usize::from(status == "failed");
    json!({
        "schema":"vega.test-results.v1",
        "ok": status == "passed",
        "snapshot": snapshot(),
        "summary": { "total":1, "passed":passed, "failed":failed, "skipped":0 },
        "cases": [{
            "id":case_id,
            "status":status,
            "backend":backend,
            "target":target,
            "duration_ms":duration_ms as f64,
            "message":message
        }],
        "exit_code":exit_code
    })
}
