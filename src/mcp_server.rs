//! Read-only MCP stdio adapter over the same local DX/AX producers as the CLI.

use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::{json, Value};

const PROTOCOL_VERSION: &str = "2025-11-25";

pub(crate) fn serve() -> Result<(), String> {
    let workspace = std::env::current_dir()
        .and_then(|path| path.canonicalize())
        .map_err(|error| format!("no se pudo resolver workspace: {error}"))?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    for line in stdin.lock().lines() {
        let line = line.map_err(|error| format!("falló lectura MCP stdio: {error}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(error) => {
                writeln!(stdout, "{}", json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":error.to_string()}}))
                    .map_err(|io| io.to_string())?;
                stdout.flush().map_err(|io| io.to_string())?;
                continue;
            }
        };
        if let Some(response) = dispatch(&request, &workspace) {
            writeln!(stdout, "{response}").map_err(|error| error.to_string())?;
            stdout.flush().map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn dispatch(request: &Value, workspace: &Path) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "vega-mcp", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Vega MCP expone consultas locales de solo lectura sobre el compilador."
        }),
        "notifications/initialized" => return None,
        "tools/list" => tools_list(),
        "tools/call" => tool_call(&params, workspace),
        _ => {
            return Some(json!({
                "jsonrpc":"2.0", "id":id,
                "error":{"code":-32601,"message":format!("método MCP no implementado: {method}")}
            }));
        }
    };
    id.map(|id| json!({"jsonrpc":"2.0", "id":id, "result":result}))
}

fn tools_list() -> Value {
    json!({
        "resultType": "complete",
        "tools": [
            {
                "name": "vega.capabilities",
                "description": "Consulta capacidades actualmente declaradas por el compilador.",
                "inputSchema": {"type":"object","properties":{},"additionalProperties":false}
            },
            {
                "name": "vega.proof.status",
                "description": "Consulta el estado real de obligaciones formales; no aprueba pruebas.",
                "inputSchema": {"type":"object","properties":{},"additionalProperties":false}
            },
            {
                "name": "vega.check",
                "description": "Ejecuta el check local canónico de Vega sobre un archivo del workspace.",
                "inputSchema": {"type":"object","required":["path"],"properties":{"path":{"type":"string","minLength":1}},"additionalProperties":false}
            },
            {
                "name": "vega.symbols",
                "description": "Obtiene símbolos y firmas del AST comprobado de un archivo del workspace.",
                "inputSchema": {"type":"object","required":["path"],"properties":{"path":{"type":"string","minLength":1}},"additionalProperties":false}
            }
        ],
        "ttlMs": 0,
        "cacheScope": "private"
    })
}

fn tool_call(params: &Value, workspace: &Path) -> Value {
    let tool = params.get("name").and_then(Value::as_str).unwrap_or("");
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let response = match tool {
        "vega.capabilities" => Ok(crate::dxax::capabilities()),
        "vega.proof.status" => Ok(crate::dxax::proof_status()),
        "vega.check" | "vega.symbols" => {
            let candidate = arguments.get("path").and_then(Value::as_str).unwrap_or("");
            match workspace_file(workspace, candidate) {
                Ok(path) if tool == "vega.symbols" => checked_symbols(&path),
                Ok(path) => checked_file(&path),
                Err(message) => Err(("workspace_denied", message)),
            }
        }
        _ => Err((
            "unknown_tool",
            format!("herramienta no implementada: {tool}"),
        )),
    };
    match response {
        Ok(content) => json!({
            "resultType": "complete",
            "content": [{"type":"text", "text": content.to_string()}],
            "structuredContent": {
                "schema":"vega.mcp-tool-result.v1",
                "tool":tool,
                "ok":true,
                "snapshot":crate::dxax::snapshot(),
                "structured_content":content
            },
            "isError":false
        }),
        Err((code, message)) => {
            let error = json!({
                "schema":"vega.mcp-error.v1",
                "code":code,
                "message":message,
                "retryable":false,
                "category":"protocol"
            });
            json!({
                "resultType":"complete",
                "content":[{"type":"text","text":message}],
                "structuredContent":{
                    "schema":"vega.mcp-tool-result.v1",
                    "tool":tool,
                    "ok":false,
                    "snapshot":crate::dxax::snapshot(),
                    "error":error
                },
                "isError":true
            })
        }
    }
}

fn workspace_file(workspace: &Path, requested: &str) -> Result<PathBuf, String> {
    if requested.is_empty() {
        return Err("path debe nombrar un archivo Vega dentro del workspace".into());
    }
    let path = workspace.join(requested);
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("no se pudo resolver path del workspace: {error}"))?;
    if !canonical.starts_with(workspace) || !canonical.is_file() {
        return Err("el path debe ser un archivo existente dentro del workspace autorizado".into());
    }
    Ok(canonical)
}

fn checked_file(path: &Path) -> Result<Value, (&'static str, String)> {
    let executable =
        std::env::current_exe().map_err(|error| ("compiler_unavailable", error.to_string()))?;
    let output = Command::new(executable)
        .arg("--format=json")
        .arg(path)
        .output()
        .map_err(|error| ("compiler_unavailable", error.to_string()))?;
    serde_json::from_slice(&output.stdout).map_err(|error| {
        (
            "invalid_compiler_response",
            format!("respuesta JSON del compilador inválida: {error}"),
        )
    })
}

fn checked_symbols(path: &Path) -> Result<Value, (&'static str, String)> {
    let source =
        std::fs::read_to_string(path).map_err(|error| ("source_unavailable", error.to_string()))?;
    let tokens = crate::lexer::Lexer::new(&source)
        .tokenize()
        .map_err(|error| ("lex_error", error.to_string()))?;
    let program = crate::parser::Parser::new(tokens)
        .parse_program()
        .map_err(|error| ("parse_error", error.to_string()))?;
    let contracts = std::fs::read_to_string("contracts/externals.vgc")
        .ok()
        .map(|contents| crate::contracts::ContractRegistry::parse(&contents))
        .transpose()
        .map_err(|error| ("contract_registry_error", error.to_string()))?
        .unwrap_or_default();
    let (errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
    if let Some(error) = errors.first() {
        return Err(("type_error", error.to_string()));
    }
    let (errors, _) = crate::checker::check_program_with_facts(&program, facts);
    if let Some(error) = errors.first() {
        return Err(("ownership_error", error.to_string()));
    }
    Ok(crate::dxax::symbols(&program, path))
}
