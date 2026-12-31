use std::path::Path;

use serde_json::{json, Value};

use super::{compiler, snapshot};

pub(crate) fn diagnostic_v2(
    code: &str,
    category: &str,
    title: &str,
    message: &str,
    component: &str,
    phase: &str,
    line: Option<usize>,
) -> Value {
    let mut diagnostic = json!({
        "schema": "vega.diagnostic.v2",
        "code": code,
        "category": category,
        "severity": "error",
        "title": title,
        "message": message,
        "producer": { "component": component, "phase": phase, "rule_id": code },
        "context": { "compiler_version": env!("CARGO_PKG_VERSION"), "language_version": "0" }
    });
    if let Some(line) = line.filter(|line| *line > 0) {
        diagnostic["context"]["source_revision"] = json!(snapshot());
        diagnostic["what"] = json!(format!("La compilación falló en la línea {line}."));
    }
    diagnostic
}

pub(crate) struct DiagnosticSourceLocation<'a> {
    pub(crate) file: &'a Path,
    pub(crate) source: &'a str,
    pub(crate) line: usize,
    pub(crate) column: Option<usize>,
}

pub(crate) fn diagnostic_v2_at(
    code: &str,
    category: &str,
    title: &str,
    message: &str,
    component: &str,
    phase: &str,
    location: DiagnosticSourceLocation<'_>,
) -> Value {
    let mut diagnostic = diagnostic_v2(
        code,
        category,
        title,
        message,
        component,
        phase,
        Some(location.line),
    );
    let Some(line_text) = location.source.lines().nth(location.line.saturating_sub(1)) else {
        return diagnostic;
    };
    let start_column = location
        .column
        .unwrap_or(1)
        .clamp(1, line_text.chars().count() + 1);
    let end_column = if location.column.is_some() {
        (start_column + 1).min(line_text.chars().count() + 1)
    } else {
        line_text.chars().count() + 1
    };
    diagnostic["primary_span"] = json!({
        "file": location.file.to_string_lossy(),
        "start": { "line": location.line, "column": start_column },
        "end": { "line": location.line, "column": end_column },
        "snippet": line_text
    });
    diagnostic
}

pub(crate) fn diagnostic_v1(v2: &Value) -> Value {
    let mut result = json!({
        "schema": "vega.diagnostic.v1",
        "code": v2["code"],
        "category": v2["category"],
        "severity": v2["severity"],
        "title": v2["title"],
        "message": v2["message"],
        "producer": v2["producer"],
        "context": v2["context"]
    });
    for key in ["primary_span", "related_locations", "what", "why", "rule"] {
        if let Some(value) = v2.get(key) {
            result[key] = value.clone();
        }
    }
    result
}

pub(crate) fn check_result_with_diagnostics(
    ok: bool,
    diagnostics: Vec<Value>,
    exit_code: i32,
) -> Value {
    json!({
        "schema": "vega.check.v1",
        "ok": ok,
        "command": "check",
        "compiler": compiler(),
        "language_version": "0",
        "project": Value::Null,
        "backend": Value::Null,
        "target": Value::Null,
        "diagnostics": diagnostics,
        "capabilities_used": [],
        "blocked_by": [],
        "exit_code": exit_code
    })
}
